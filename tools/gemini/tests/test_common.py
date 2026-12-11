"""定義、レスポンス、生成 CLI と記録をモックで検証する。"""

import base64
from contextlib import redirect_stdout
import hashlib
from io import BytesIO, StringIO
import json
import os
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch
from urllib.error import HTTPError, URLError

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import common
import generate_images
import generate_music
import generate_speech

KEY = "TEST_KEY_DO_NOT_LEAK"


def block(kind, data):
    mime_type = {"image": "image/png", "audio": "audio/mpeg"}[kind]
    return {"type": kind, "mime_type": mime_type, "data": base64.b64encode(data).decode()}


def response(*content, status="completed"):
    return {
        "id": "v1_example", "status": status, "model": "response-model",
        "usage": {"total_tokens": 16},
        "steps": [{"type": "model_output", "content": list(content)}],
    }


def http_error(code, message="秘密のあるヘッダー: " + KEY):
    return HTTPError(common.ENDPOINT, code, message, {"x-goog-api-key": KEY},
                     BytesIO(json.dumps({"error": {"code": code, "message": message}}).encode()))


class DefinitionsTest(unittest.TestCase):
    def test_shipped_definitions(self):
        cases = {
            "image": (13, {"prompt", "aspect_ratio", "image_size", "max_long_edge"}),
            "music": (5, {"prompt"}),
            "speech": (7, {"text", "style", "voice"}),
        }
        ids = set()
        for kind, (count, fields) in cases.items():
            with self.subTest(kind=kind), TemporaryDirectory() as directory:
                root = Path(directory)
                items = common.load_definitions(common.definition_path(kind), kind, root)
                self.assertEqual(len(items), count)
                self.assertTrue(all(item["status"] == "ready" for item in items))
                for item in items:
                    self.assertNotIn(item["id"], ids)
                    ids.add(item["id"])
                    self.assertTrue((fields | {"id", "title", "group", "model", "output", "status",
                                                "cost_usd_per_call"}).issubset(item))
                    self.assertTrue(any(allowed in Path(item["output"]).parents
                                        for allowed in common.DIRECTORIES[kind]))
                    self.assertIn(root, common.output_path(root, kind, item["output"]).parents)

    def test_decisions_validation(self):
        decision = {"date": "2026-12-10", "by": "本人", "text": "世界観を決定"}
        document = {"defaults": {}, "items": []}
        with TemporaryDirectory() as directory:
            path = Path(directory) / "definitions.json"
            path.write_text(common.json_text(document), encoding="utf-8")
            self.assertEqual(common.load_definition_document(path, "image"), ([], []))
            document["decisions"] = [decision]
            path.write_text(common.json_text(document), encoding="utf-8")
            self.assertEqual(common.load_definition_document(path, "image"), ([decision], []))
            bad_decisions = (
                None, {}, [None], [{"date": "2026-12-10", "by": "本人"}],
                [{**decision, "extra": "余分な項目"}], [{**decision, "by": 1}],
                [{**decision, "text": " "}], [{**decision, "date": 20261210}],
                [{**decision, "date": "20261210"}], [{**decision, "date": "2026-02-30"}],
            )
            for value in bad_decisions:
                with self.subTest(value=value):
                    document["decisions"] = value
                    path.write_text(common.json_text(document), encoding="utf-8")
                    with self.assertRaisesRegex(common.ToolError, "decisions"):
                        common.load_definitions(path, "image")

    def test_invalid_adoption(self):
        document = common.read_json(common.definition_path("image"))
        with TemporaryDirectory() as directory:
            path = Path(directory) / "definitions.json"
            for value in ("pending", "", None, False, [], {}):
                with self.subTest(value=value):
                    document["items"][0]["adoption"] = value
                    path.write_text(common.json_text(document), encoding="utf-8")
                    with self.assertRaisesRegex(common.ToolError, "adoption"):
                        common.load_definitions(path, "image")

    def test_override_suffix_and_duplicate(self):
        defaults = {
            "model": "既定のモデル", "status": "ready", "group": "music",
            "cost_usd_per_call": 0.04, "prompt_suffix": "共通の指定",
        }
        overrides = [
            {"id": "one", "title": "タイトル", "prompt": "曲", "output": "assets/audio/one.mp3"},
            {"id": "two", "title": "タイトル", "prompt": "別の曲", "output": "assets/audio/two.mp3",
             "model": "別のモデル", "cost_usd_per_call": 0.08, "prompt_suffix": "", "status": "pending"},
        ]
        with TemporaryDirectory() as directory:
            path = Path(directory) / "definitions.json"
            path.write_text(
                common.json_text({"defaults": defaults, "items": overrides}), encoding="utf-8"
            )
            one, two = common.load_definitions(path, "music", Path(directory))
            self.assertEqual(common.full_prompt(one), "曲\n\n共通の指定")
            self.assertEqual(common.full_prompt(two), "別の曲")
            self.assertEqual(two["model"], "別のモデル")
            self.assertEqual(two["cost_usd_per_call"], 0.08)
            self.assertEqual(two["status"], "pending")
            overrides[1]["id"] = "one"
            path.write_text(
                common.json_text({"defaults": defaults, "items": overrides}), encoding="utf-8"
            )
            with self.assertRaisesRegex(common.ToolError, "id が重複"):
                common.load_definitions(path, "music", Path(directory))

    def test_disallow_outside_output(self):
        for output in ("assets/concept/../audio/escape.png", "assets/other/example.png", "/tmp/example.png"):
            with self.subTest(output=output), self.assertRaises(common.ToolError):
                common.output_path(common.ROOT, "image", output)


class ResponseTest(unittest.TestCase):
    def test_last_matching_block_across_model_output_steps(self):
        for kind in ("image", "audio"):
            with self.subTest(kind=kind):
                result = response(block(kind, b"first"), {"type": "text", "text": "甲"})
                result["steps"] += [
                    {"type": "model_output", "content": [block(kind, b"last"), {"type": "text", "text": "乙"}]},
                    {"type": "user_input", "content": [block(kind, b"ignored")]},
                ]
                media = common.extract_media(result, kind)
                self.assertEqual(media.data, b"last")
                self.assertEqual(media.text, "甲\n乙")

    def test_no_output(self):
        cases = (response(block("image", b"excluded"), status="failed"), response(block("audio", b"other")),
                 response(block("image", b"first"), {"type": "image", "data": "*"}))
        for result in cases:
            with self.subTest(result=result):
                with self.assertRaisesRegex(common.NoOutput, "生成物なし") as raised:
                    common.extract_media(result, "image")
                self.assertNotIn('"data"', str(raised.exception))

    def test_http_request_headers_and_timeout(self):
        reply = BytesIO(b'{"status":"completed"}')
        payload = {"model": "モデル", "input": "プロンプト"}
        with patch.object(common.request, "urlopen", return_value=reply) as opener:
            self.assertEqual(common.post_interaction(payload, KEY, 120), {"status": "completed"})
        message = opener.call_args.args[0]
        self.assertEqual(message.full_url, common.ENDPOINT)
        self.assertNotIn(KEY, message.full_url)
        self.assertEqual(message.get_method(), "POST")
        self.assertEqual({name.lower(): value for name, value in message.header_items()}, {
            "x-goog-api-key": KEY, "api-revision": "2026-05-20", "content-type": "application/json",
        })
        self.assertEqual(json.loads(message.data), payload)
        self.assertEqual(opener.call_args.kwargs, {"timeout": 120})

    def test_request_shapes(self):
        image = common.load_definitions(common.definition_path("image"), "image")[0]
        music = common.load_definitions(common.definition_path("music"), "music")[0]
        speech = common.load_definitions(common.definition_path("speech"), "speech")[0]
        payload, prompt = generate_images.build_request(image)
        self.assertEqual(payload, {"model": "gemini-nano-banana-3", "input": [{"type": "text", "text": prompt}],
                                   "response_format": {"type": "image", "mime_type": "image/png",
                                                       "aspect_ratio": "16:9", "image_size": "2K"}})
        payload, prompt = generate_music.build_request(music)
        self.assertEqual(payload, {"model": "lyria-3-clip-preview", "input": prompt})
        payload, spoken = generate_speech.build_request(speech)
        self.assertEqual(payload, {
            "model": "gemini-3.8-flash-tts",
            "input": [{"type": "user_input", "content": [{"type": "text", "text": spoken["text"],
                        "annotations": [{"type": "speech_metadata", "style": spoken["style"]}]}]}],
            "response_format": {"type": "audio"},
            "generation_config": {"speech_config": [{"voice": "Kore"}]},
        })


class CliTest(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.log = self.root / "tools/gemini/generation_log.jsonl"
        self.log.parent.mkdir(parents=True)
        self.target = self.root / "assets/concept/key_visual/kv_a_tidal_port.webp"
        self.attempts = Mock()
        self.pause = Mock()
        self.good = response(block("image", b"image"), {"type": "text", "text": f"生成済み {KEY}"})
        self.good["usage"]["echo"] = {KEY: KEY}
        self.attempts.return_value = self.good
        self.key = KEY

    def cli(self, *args):
        def convert(item, media, path):
            path.write_bytes(media.data)
            return {"width": 100, "height": 50, "mime_type": media.mime_type}, None

        stdout = StringIO()
        environment = {"GEMINI_API_KEY": self.key} if self.key else {}
        with patch.dict(os.environ, environment, clear=True), redirect_stdout(stdout):
            with patch.object(common, "check_dependencies"), patch.object(generate_images, "convert", convert):
                status = generate_images.main(list(args), root=self.root, send=self.attempts, pause=self.pause)
        log = self.log.read_text(encoding="utf-8") if self.log.exists() else ""
        self.assertNotIn(KEY, stdout.getvalue() + log)
        return status, stdout.getvalue(), [json.loads(line) for line in log.splitlines()]

    def test_retry_429_then_success_and_redact_records(self):
        self.attempts.side_effect = [http_error(429), self.good]
        status, stdout, log = self.cli("--only", "kv_a_tidal_port")
        self.assertEqual(status, 0)
        self.assertEqual(self.attempts.call_count, 2)
        self.pause.assert_called_once_with(5)
        self.assertEqual([row["result"] for row in log], ["http_429", "ok"])
        self.assertEqual([row["estimated_cost_usd"] for row in log], [0, 0.06])
        meta = common.meta_path(self.target).read_text(encoding="utf-8")
        self.assertNotIn(KEY, meta)
        record = json.loads(meta)
        self.assertEqual(record["attempts"], 2)
        self.assertEqual(record["response_model"], "response-model")
        self.assertEqual(record["usage"]["total_tokens"], 16)
        self.assertEqual(record["output"]["sha256"], hashlib.sha256(b"image").hexdigest())
        self.assertEqual(record["output"]["bytes"], 5)
        self.assertNotIn("input", record["request"])
        self.assertIn("API 呼び出し 2 回", stdout)

    def test_400_stops_then_continues_with_next_item(self):
        self.attempts.side_effect = [http_error(400), self.good]
        status, stdout, log = self.cli("--only", "kv_a_tidal_port,kv_b_highland_relay")
        self.assertEqual(status, 1)
        self.assertEqual([row["result"] for row in log], ["http_400", "ok"])
        self.assertIn("成功 1 / 省略 0 / 失敗 1", stdout)
        self.assertFalse(self.target.exists())
        self.pause.assert_not_called()

    def test_retry_limit_and_delays(self):
        self.attempts.side_effect = [URLError(TimeoutError(KEY)) for _ in range(3)]
        status, _, log = self.cli("--only", "kv_a_tidal_port", "--max-attempts", "3")
        self.assertEqual(status, 1)
        self.assertEqual(self.attempts.call_count, 3)
        self.assertEqual([call.args[0] for call in self.pause.call_args_list], [5, 15])
        self.assertEqual([row["result"] for row in log], ["timeout"] * 3)

    def test_proxy_403_stops(self):
        self.attempts.side_effect = URLError(OSError(f"Tunnel connection failed: 403 {KEY}"))
        status, stdout, log = self.cli("--only", "kv_a_tidal_port")
        self.assertEqual(status, 1)
        self.assertIn("プロキシ接続が拒否されました (HTTP 403)", stdout)
        self.assertEqual([row["result"] for row in log], ["http_403"])
        self.attempts.assert_called_once()
        self.pause.assert_not_called()

    def test_no_output_stops_and_counts_cost(self):
        self.attempts.return_value = response(block("image", KEY.encode()), status="failed")
        status, stdout, log = self.cli("--only", "kv_a_tidal_port")
        self.assertEqual(status, 1)
        self.assertIn("生成物なし", stdout)
        self.assertNotIn('"data"', stdout)
        self.assertEqual([row["result"] for row in log], ["no_output"])
        self.assertEqual(log[0]["estimated_cost_usd"], 0.06)
        self.attempts.assert_called_once()
        self.pause.assert_not_called()

    def test_fetch_exception_removes_key(self):
        self.attempts.side_effect = URLError(KEY)
        item = {"id": "sample", "model": "model", "cost_usd_per_call": 0.06}
        with self.assertRaises(common.ToolError) as raised:
            common.fetch_media("image", item, {}, KEY, 300, 1, StringIO(), common.Totals(),
                               self.attempts, self.pause, Mock())
        self.assertNotIn(KEY, str(raised.exception))

    def test_skip_existing_and_force_overwrite(self):
        self.target.parent.mkdir(parents=True)
        self.target.write_bytes(b"old")
        status, stdout, _ = self.cli("--only", "kv_a_tidal_port")
        self.assertEqual(status, 0)
        self.assertIn("既存のため省略", stdout)
        self.assertEqual(self.target.read_bytes(), b"old")
        self.attempts.assert_not_called()
        status, _, _ = self.cli("--only", "kv_a_tidal_port", "--force")
        self.assertEqual(status, 0)
        self.assertEqual(self.target.read_bytes(), b"image")
        self.attempts.assert_called_once()

    def test_budget_blocks_request(self):
        status, stdout, log = self.cli("--all", "--max-cost", "0.47")
        self.assertEqual(status, 3)
        self.assertIn("対象 13 件、見積もり合計 $0.78", stdout)
        self.assertEqual(log, [])
        self.attempts.assert_not_called()

    def test_selection_and_keyless_modes(self):
        self.key = None
        self.assertEqual(self.cli("--all")[:2], (2, "GEMINI_API_KEY が未設定\n"))
        document = common.read_json(common.definition_path("image"))
        for item in document["items"]:
            if item["id"] in {"weapon_02_marksman_sheet", "weapon_03_sidearm_sheet"}:
                item["status"] = "pending"
        path = self.root / "definitions.json"
        path.write_text(common.json_text(document), encoding="utf-8")
        definitions = ("--definitions", str(path))
        self.assertIn("pending", self.cli(*definitions, "--list")[1])
        self.assertIn("対象 1 件", self.cli(*definitions, "--group", "weapon", "--dry-run")[1])
        self.assertIn("対象 3 件", self.cli(*definitions, "--group", "weapon", "--dry-run", "--include-pending")[1])
        self.assertIn("対象 1 件", self.cli(*definitions, "--only", "weapon_03_sidearm_sheet", "--dry-run")[1])
        self.assertIn("対象 3 件", self.cli("--group", "key_visual", "--dry-run")[1])
        self.assertEqual(self.cli("--only", "unknown", "--dry-run")[0], 2)
        self.assertEqual(self.cli()[0], 2)
        self.assertFalse(self.log.exists())
        self.attempts.assert_not_called()
