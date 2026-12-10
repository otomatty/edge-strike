"""素材生成に共通の定義読み込み、通信、記録、CLI。"""

import argparse
import base64
import binascii
from dataclasses import dataclass
from datetime import date, datetime, timezone
from decimal import Decimal, InvalidOperation
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time
from urllib import error, request

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parents[1]
ENDPOINT = "https://generativelanguage.googleapis.com/v1beta/interactions"
API_REVISION = "2026-05-20"
KINDS = {"image": "images", "music": "music", "speech": "speech"}
FORMATS = {"image": {".png", ".webp"}, "music": {".mp3", ".ogg"}, "speech": {".ogg"}}
DIRECTORIES = {
    "image": (Path("assets/concept"), Path("assets/textures")),
    "music": (Path("assets/audio"),),
    "speech": (Path("assets/audio"),),
}
RETRY_DELAYS = (5, 15)


class ToolError(Exception):
    """利用者に表示できるエラー。"""


class NoOutput(ToolError):
    """API から使用可能な生成物が返らなかった。"""


@dataclass
class Media:
    data: bytes
    mime_type: str
    text: str


@dataclass
class Totals:
    success: int = 0
    skipped: int = 0
    failed: int = 0
    calls: int = 0
    cost: Decimal = Decimal("0")


def now():
    return datetime.now(timezone.utc).isoformat()


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def json_text(value):
    return json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False) + "\n"


def redact(value, key):
    if not key:
        return value
    if isinstance(value, str):
        return value.replace(key, "[伏字]")
    if isinstance(value, list):
        return [redact(item, key) for item in value]
    if isinstance(value, dict):
        return {redact(name, key): redact(item, key) for name, item in value.items()}
    if isinstance(value, (int, float, bool)) and key in json.dumps(value):
        return "[伏字]"
    return value


def definition_path(kind):
    return SCRIPT_DIR / "definitions" / f"{KINDS[kind]}.json"


def meta_path(output):
    return output.with_name(output.name + ".meta.json")


def output_path(root, kind, value):
    path = Path(value)
    if (path.is_absolute() or ".." in path.parts or path.suffix not in FORMATS[kind]
            or not any(directory in path.parents for directory in DIRECTORIES[kind])):
        raise ToolError("output が許可された場所または形式ではありません")
    root = root.resolve()
    output = root / path
    if not any(root / directory in output.resolve().parents for directory in DIRECTORIES[kind]):
        raise ToolError("output の参照先が許可された場所の外です")
    return output


def parse_cost(value):
    try:
        result = Decimal(str(value))
    except InvalidOperation:
        raise ToolError("費用には 0 以上の数値を指定してください") from None
    if not result.is_finite() or result < 0:
        raise ToolError("費用には 0 以上の有限な数値を指定してください")
    try:
        finite = math.isfinite(float(result))
    except OverflowError:
        finite = False
    if not finite:
        raise ToolError("費用の数値が大きすぎます")
    return result


def validate_item(item, kind, root):
    fields = ["id", "title", "group", "model", "output", "status"]
    fields += {"image": ["prompt", "aspect_ratio", "image_size"],
               "music": ["prompt"], "speech": ["text", "style", "voice"]}[kind]
    for field in fields:
        if not isinstance(item.get(field), str) or not item[field].strip():
            raise ToolError(f"必須項目 {field} に文字列を指定してください")
    if not re.fullmatch(r"[a-z0-9_]+", item["id"]):
        raise ToolError("id には英小文字・数字・アンダースコアを指定してください")
    if item["status"] not in {"ready", "pending"}:
        raise ToolError("status には ready または pending を指定してください")
    if "adoption" in item and item["adoption"] not in ("adopted", "rejected"):
        raise ToolError("adoption には adopted または rejected を指定してください")
    for field in ("prompt_suffix", "note"):
        if field in item and not isinstance(item[field], str):
            raise ToolError(f"{field} には文字列を指定してください")
    output_path(root, kind, item["output"])
    parse_cost(item.get("cost_usd_per_call"))
    if kind == "image":
        if item["image_size"] not in {"1K", "2K", "4K", "8K"}:
            raise ToolError("image_size には 1K、2K、4K、8K のいずれかを指定してください")
        maximum = item.get("max_long_edge", 2048)
        if type(maximum) is not int or maximum < 1:
            raise ToolError("max_long_edge には正の整数を指定してください")
    if kind == "music" and "trim" in item:
        trim = item["trim"]
        if not isinstance(trim, dict):
            raise ToolError("trim には start、duration、fade_out を指定してください")
        for field in ("start", "duration", "fade_out"):
            parse_cost(trim.get(field))
        if float(trim["duration"]) <= 0 or float(trim["fade_out"]) > float(trim["duration"]):
            raise ToolError("trim の duration は正数、fade_out は duration 以下にしてください")


def validate_decisions(decisions):
    if not isinstance(decisions, list):
        raise ToolError("decisions には配列を指定してください")
    for index, decision in enumerate(decisions, 1):
        if (not isinstance(decision, dict) or decision.keys() != {"date", "by", "text"}
                or any(not isinstance(value, str) or not value.strip() for value in decision.values())):
            raise ToolError(f"decisions の {index} 件目には date、by、text を文字列で指定してください")
        try:
            if date.fromisoformat(decision["date"]).isoformat() == decision["date"]:
                continue
        except ValueError:
            pass
        raise ToolError(f"decisions の {index} 件目の date には YYYY-MM-DD 形式の有効な日付を指定してください")


def load_definition_document(path, kind, root=ROOT):
    try:
        document = read_json(path)
    except (OSError, ValueError):
        raise ToolError("定義ファイルを読み込めません") from None
    if (not isinstance(document, dict) or not isinstance(document.get("defaults"), dict)
            or not isinstance(document.get("items"), list)):
        raise ToolError("定義ファイルに defaults オブジェクトと items 配列が必要です")
    decisions = document.get("decisions", [])
    validate_decisions(decisions)
    result = []
    ids = set()
    for index, overrides in enumerate(document["items"], 1):
        if not isinstance(overrides, dict):
            raise ToolError(f"定義の {index} 件目にはオブジェクトを指定してください")
        item = {**document["defaults"], **overrides}
        try:
            validate_item(item, kind, root)
        except ToolError as exc:
            raise ToolError(f"定義の {index} 件目: {exc}") from None
        if item["id"] in ids:
            raise ToolError(f"id が重複しています: {item['id']}")
        ids.add(item["id"])
        result.append(item)
    return decisions, result


def load_definitions(path, kind, root=ROOT):
    _, items = load_definition_document(path, kind, root)
    return items


def full_prompt(item):
    suffix = item.get("prompt_suffix")
    return f"{item['prompt']}\n\n{suffix}" if suffix else item["prompt"]


def post_interaction(payload, key, timeout):
    message = request.Request(
        ENDPOINT,
        data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
        headers={"Content-Type": "application/json", "Api-Revision": API_REVISION},
        method="POST",
    )
    message.add_unredirected_header("x-goog-api-key", key)
    with request.urlopen(message, timeout=timeout) as response:
        raw = response.read()
    try:
        return json.loads(raw)
    except ValueError:
        raise NoOutput("生成物なし: JSON レスポンスを読み込めません") from None


def json_objects(value):
    if isinstance(value, list):
        return (item for item in value if isinstance(item, dict))
    return ()


def extract_media(response, wanted):
    if not isinstance(response, dict):
        raise NoOutput("生成物なし: レスポンスがオブジェクトではありません")
    block = None
    texts = []
    content_types = []
    for step in json_objects(response.get("steps")):
        if step.get("type") != "model_output":
            continue
        for content in json_objects(step.get("content")):
            category = content.get("type")
            if category in ("image", "audio", "text"):
                content_types.append(category)
            if category == wanted:
                block = content
            if category == "text" and isinstance(content.get("text"), str):
                texts.append(content["text"])
    if response.get("status") == "completed" and block is not None:
        try:
            data = base64.b64decode(block.get("data"), validate=True)
        except (ValueError, TypeError, binascii.Error):
            data = b""
        if data:
            return Media(data, block.get("mime_type"), "\n".join(texts))
    # 本文やヘッダーを転記せず、生成状態とブロックの種類を示す。
    status = response.get("status")
    if not isinstance(status, str) or not re.fullmatch(r"[a-z_]{1,40}", status):
        status = "不明"
    summary = {"status": status, "content_types": content_types}
    raise NoOutput("生成物なし: " + json.dumps(summary, ensure_ascii=False))


def write_log(stream, kind, item, attempt, result, cost, message, key):
    row = {
        "time": now(), "kind": kind, "id": item["id"], "model": item["model"],
        "attempt": attempt, "result": result, "estimated_cost_usd": float(cost),
        "error": message,
    }
    stream.write(json.dumps(redact(row, key), ensure_ascii=False) + "\n")
    stream.flush()


def fetch_media(kind, item, payload, key, timeout, max_attempts, stream, totals,
                send, pause, display):
    unit_cost = parse_cost(item["cost_usd_per_call"])
    for attempt in range(1, max_attempts + 1):
        totals.calls += 1
        cost = Decimal("0")
        retry = False
        try:
            response = send(payload, key, timeout)
            media = extract_media(response, "image" if kind == "image" else "audio")
        except error.HTTPError as exc:
            code = exc.code
            exc.close()
            result = f"http_{code}"
            message = f"HTTP {code}"
            retry = code == 429 or 500 <= code < 600
        except NoOutput as exc:
            result, message, cost = "no_output", str(exc), unit_cost
        except (OSError, http.client.HTTPException, ValueError) as exc:
            reason = exc.reason if isinstance(exc, error.URLError) else exc
            proxy = re.search(r"Tunnel connection failed: (\d{3})\b", str(reason))
            if isinstance(reason, TimeoutError):
                result, message, retry = "timeout", "通信がタイムアウトしました", True
            elif proxy:
                code = int(proxy[1])
                result, message = f"http_{code}", f"プロキシ接続が拒否されました (HTTP {code})"
                retry = code == 429 or 500 <= code < 600
            else:
                result, message = "network_error", "接続に失敗しました"
                retry = isinstance(exc, (OSError, http.client.HTTPException))
        else:
            result, message, cost = "ok", None, unit_cost
        totals.cost += cost
        write_log(stream, kind, item, attempt, result, cost, message, key)
        if result == "ok":
            return response, media, attempt
        if not retry or attempt == max_attempts:
            raise ToolError(redact(message, key))
        delay = RETRY_DELAYS[attempt - 1]
        display(f"{item['id']}: {message}。{delay} 秒後に再試行します")
        pause(delay)


def run_command(args):
    try:
        return subprocess.run(
            args, check=True, capture_output=True, text=True, encoding="utf-8", errors="replace",
            env={name: value for name, value in os.environ.items() if name != "GEMINI_API_KEY"},
        )
    except FileNotFoundError:
        raise ToolError(f"{args[0]} が見つかりません。PATH に追加してください") from None
    except (subprocess.SubprocessError, OSError):
        raise ToolError(f"{args[0]} の処理に失敗しました") from None


def inspect_audio(path):
    probe = run_command([
        "ffprobe", "-v", "error", "-select_streams", "a:0",
        "-show_entries", "stream=sample_rate,channels:format=duration", "-of", "json", str(path),
    ])
    volume = run_command([
        "ffmpeg", "-nostdin", "-hide_banner", "-i", str(path), "-map", "0:a:0",
        "-af", "volumedetect", "-f", "null", "-",
    ])
    try:
        details = json.loads(probe.stdout)
        stream = details["streams"][0]
        duration = float(details["format"]["duration"])
        rate, channels = int(stream["sample_rate"]), int(stream["channels"])
        match = re.search(r"max_volume:\s*(-?(?:\d+(?:\.\d+)?|inf))\s*dB", volume.stderr)
        if match is None or not math.isfinite(duration) or duration <= 0 or min(rate, channels) <= 0:
            raise ValueError
        peak = float(match[1])
    except (KeyError, IndexError, TypeError, ValueError):
        raise ToolError("音声の長さ、形式または最大振幅を取得できません") from None
    return {
        "duration_seconds": duration, "sample_rate": rate, "channels": channels,
        "max_volume_dbfs": peak if math.isfinite(peak) else None,
        "silent_suspected": peak < -50,
    }


def check_dependencies(kind):
    if kind == "image":
        try:
            from PIL import Image
        except ImportError:
            raise ToolError("Pillow が見つかりません。requirements.txt から導入してください") from None
    else:
        for executable in ("ffmpeg", "ffprobe"):
            if shutil.which(executable) is None:
                raise ToolError(f"{executable} が見つかりません。PATH に追加してください")


def save_generation(item, output, response, media, attempt, payload, prompt, convert, key):
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".gemini-", dir=output.parent) as directory:
        staged = Path(directory) / output.name
        inspection, extra = convert(item, media, staged)
        data = staged.read_bytes()
        metadata = {
            "id": item["id"], "title": item["title"], "model": item["model"],
            "response_model": response.get("model"), "prompt": prompt,
            "request": {name: value for name, value in payload.items() if name != "input"},
            "generated_at": now(), "interaction_id": response.get("id"),
            "usage": response.get("usage"), "attempts": attempt,
            "estimated_cost_usd": float(parse_cost(item["cost_usd_per_call"])),
            "output": {"path": item["output"], "bytes": len(data),
                       "sha256": hashlib.sha256(data).hexdigest()},
            **inspection,
        }
        if media.text:
            metadata["model_text"] = media.text
        if isinstance(prompt, dict):
            metadata.update(prompt)
        staged_meta = meta_path(staged)
        staged_meta.write_text(json_text(redact(metadata, key)), encoding="utf-8")
        if extra is not None:
            extra.replace(output.with_name(extra.name))
        staged_meta.replace(meta_path(output))
        staged.replace(output)
    return inspection


class JapaneseParser(argparse.ArgumentParser):
    def __init__(self, **kwargs):
        super().__init__(add_help=False, allow_abbrev=False, **kwargs)
        self._optionals.title = "オプション"
        self.add_argument("-h", "--help", action="help", help="このヘルプを表示する")

    def format_help(self):
        return super().format_help().replace("usage: ", "使い方: ", 1)

    def error(self, message):
        self.exit(2, "引数が不正です。--help で使い方を確認してください。\n")


def make_parser(kind):
    label = {"image": "画像", "music": "音楽", "speech": "アナウンス音声"}[kind]
    parser = JapaneseParser(description=f"Gemini API で{label}を生成する")
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--list", action="store_true", help="定義と出力の有無を一覧表示する")
    selection.add_argument("--only", metavar="ID", help="生成する ID をカンマ区切りで指定する")
    selection.add_argument("--group", metavar="GROUP", help="指定したグループの素材を生成する")
    selection.add_argument("--all", action="store_true", help="すべての対象素材を生成する")
    parser.add_argument("--force", action="store_true", help="既存の出力を作り直す")
    parser.add_argument("--include-pending", action="store_true", help="保留中の素材を対象に含める")
    parser.add_argument("--dry-run", action="store_true", help="対象と費用の見積もりを表示する")
    parser.add_argument("--max-attempts", type=int, metavar="N", default=2, help="最大試行回数 (1～3、既定 2)")
    parser.add_argument("--definitions", type=Path, metavar="PATH", default=definition_path(kind),
                        help="使用する定義ファイルを指定する")
    parser.add_argument("--max-cost", metavar="USD", default="5.0", help="見積もりの上限 (米ドル、既定 5.0)")
    return parser


def select_items(items, args):
    if args.only is not None:
        ids = {value.strip() for value in args.only.split(",")}
        unknown = ids - {item["id"] for item in items}
        if unknown:
            raise ToolError("未知の id: " + ", ".join(repr(value) for value in sorted(unknown)))
        return [item for item in items if item["id"] in ids]
    if args.group is not None and not any(item["group"] == args.group for item in items):
        raise ToolError(f"未知の group: {args.group!r}")
    return [item for item in items if (args.all or item["group"] == args.group)
            and (item["status"] == "ready" or args.include_pending)]


def run_jobs(kind, jobs, args, root, key, timeout, build_request, convert, send, pause, display, totals):
    log = root / "tools/gemini/generation_log.jsonl"
    try:
        check_dependencies(kind)
        with log.open("a", encoding="utf-8") as stream:
            for item, output in jobs:
                try:
                    payload, prompt = build_request(item)
                    response, media, attempt = fetch_media(
                        kind, item, payload, key, timeout, args.max_attempts, stream, totals,
                        send, pause, display,
                    )
                    inspection = save_generation(item, output, response, media, attempt,
                                                 payload, prompt, convert, key)
                except (ToolError, OSError, ValueError) as exc:
                    totals.failed += 1
                    detail = str(exc) if isinstance(exc, ToolError) else "生成物または記録を処理できません"
                    display(f"{item['id']}: {detail}")
                    continue
                totals.success += 1
                if inspection.get("silent_suspected"):
                    display(f"{item['id']}: 無音の疑い")
                display(f"{item['id']}: 生成完了")
    except (ToolError, OSError) as exc:
        totals.failed += len(jobs)
        display(str(exc) if isinstance(exc, ToolError) else "生成ログを開けません")


def run_cli(kind, timeout, build_request, convert, argv=None, *, root=None, send=None, pause=None):
    root = ROOT if root is None else root
    send = post_interaction if send is None else send
    pause = time.sleep if pause is None else pause
    parser = make_parser(kind)
    args = parser.parse_args(argv)
    if not (args.list or args.only is not None or args.group is not None or args.all):
        parser.print_help()
        return 2

    key = os.environ.get("GEMINI_API_KEY")
    if not (args.list or args.dry_run or key):
        print("GEMINI_API_KEY が未設定")
        return 2

    def display(message):
        print(redact(message, key))

    try:
        if not 1 <= args.max_attempts <= 3:
            raise ToolError("--max-attempts は 1～3 を指定してください")
        max_cost = parse_cost(args.max_cost)
        items = load_definitions(args.definitions, kind, root)
        if args.list:
            for item in items:
                exists = output_path(root, kind, item["output"]).is_file()
                state = "あり" if exists else "なし"
                display(f"{item['id']}  {item['status']}  出力: {state}  ${item['cost_usd_per_call']}")
            return 0
        selected = select_items(items, args)
        jobs = []
        totals = Totals()
        for item in selected:
            output = output_path(root, kind, item["output"])
            if output.is_file() and not args.force:
                display(f"{item['id']}: 既存のため省略")
                totals.skipped += 1
            else:
                jobs.append((item, output))
                display(f"{item['id']}: {item['output']} (${item['cost_usd_per_call']})")
        estimate = sum((parse_cost(item["cost_usd_per_call"]) for item, _ in jobs), Decimal("0"))
        display(f"対象 {len(jobs)} 件、見積もり合計 ${estimate:f}")
        if estimate > max_cost:
            display(f"見積もり合計が上限 ${max_cost:f} を超えています")
            return 3
    except ToolError as exc:
        display(str(exc))
        return 2
    if args.dry_run:
        return 0
    if jobs:
        run_jobs(kind, jobs, args, root, key, timeout, build_request, convert, send, pause, display, totals)
    display(f"成功 {totals.success} / 省略 {totals.skipped} / 失敗 {totals.failed}、"
            f"API 呼び出し {totals.calls} 回、概算 ${totals.cost:f}")
    return 1 if totals.failed else 0
