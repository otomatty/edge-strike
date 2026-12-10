"""定義と生成記録から素材の Markdown 一覧を作る。"""

from html import escape
import os
import re
from urllib.parse import quote

from common import (JapaneseParser, ROOT, ToolError, definition_path, full_prompt,
                    load_definitions, meta_path, output_path, read_json)

NOTICE = "このファイルは `tools/gemini/build_gallery.py` が生成する。手で編集しない"


def code_block(value):
    fence = "`" * max(3, max((len(run) + 1 for run in re.findall(r"`+", value)), default=0))
    return f"{fence}\n{value}\n{fence}"


def entries(root, kind):
    for item in load_definitions(definition_path(kind), kind, root):
        output = output_path(root, kind, item["output"])
        exists = output.is_file()
        metadata = {}
        if exists and meta_path(output).is_file():
            try:
                metadata = read_json(meta_path(output))
            except (OSError, ValueError):
                raise ToolError(f"{item['id']} の生成記録を読み込めません") from None
            if not isinstance(metadata, dict):
                raise ToolError(f"{item['id']} の生成記録がオブジェクトではありません")
        yield item, output, exists, metadata


def link_path(output, gallery):
    return quote(os.path.relpath(output, gallery.parent).replace(os.sep, "/"), safe="/")


def not_generated(item):
    return f"未生成(status: {item['status']})"


def display_prompt(item, metadata, kind):
    if kind == "speech":
        sent = metadata.get("prompt")
        if not isinstance(sent, dict):
            sent = metadata
        text, style, voice = (sent.get(name, item[name]) for name in ("text", "style", "voice"))
        return f"読み上げ文\n\n{code_block(text)}\n\n話し方\n\n{code_block(style)}\n\n声: {voice}"
    return code_block(metadata.get("prompt") or full_prompt(item))


def image_gallery(root, gallery):
    sections = {}
    for item, output, exists, metadata in entries(root, "image"):
        section = sections.setdefault(item["group"], [])
        image = f"![{item['id']}]({link_path(output, gallery)})" if exists else not_generated(item)
        section.extend([
            f"### {item['title']} (`{item['id']}`)", image,
            f"モデル ID: {metadata.get('model', item['model'])}",
            f"生成日時: {metadata.get('generated_at') or '—'}",
            display_prompt(item, metadata, "image"),
        ])
        if item.get("note"):
            section.append(escape(item["note"]))
        section.append("- [ ] 既存作品に似ていないことを確認した")
    parts = [NOTICE, "# 画像素材"]
    for group, section in sections.items():
        parts.extend([f"## {group}", *section])
    return "\n\n".join(parts) + "\n"


def table_cell(value):
    return str(value).replace("|", r"\|").replace("\n", "<br>")


def audio_gallery(root, gallery):
    table = [
        "| ID | タイトル | ファイル | モデル | 長さ | 生成日時 |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    prompts = ["## プロンプトと読み上げ文"]
    for kind in ("music", "speech"):
        for item, output, exists, metadata in entries(root, kind):
            file = f"[{output.name}]({link_path(output, gallery)})" if exists else not_generated(item)
            seconds = metadata.get("duration_seconds")
            duration = f"{seconds:.2f} 秒" if isinstance(seconds, (int, float)) else "—"
            cells = (f"`{item['id']}`", item["title"], file, metadata.get("model", item["model"]),
                     duration, metadata.get("generated_at") or "—")
            table.append("| " + " | ".join(map(table_cell, cells)) + " |")
            prompts.extend([f"### {item['title']} (`{item['id']}`)", display_prompt(item, metadata, kind)])
    return "\n\n".join([NOTICE, "# 音声素材", "\n".join(table), *prompts]) + "\n"


def main(argv=None, *, root=ROOT):
    parser = JapaneseParser(description="素材の Markdown 一覧を作り直す")
    parser.parse_args(argv)
    image_path = root / "assets/concept/README.md"
    audio_path = root / "assets/audio/README.md"
    try:
        galleries = [(image_path, image_gallery(root, image_path)), (audio_path, audio_gallery(root, audio_path))]
        for path, markdown in galleries:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(markdown, encoding="utf-8")
    except (ToolError, OSError) as exc:
        print(str(exc) if isinstance(exc, ToolError) else "一覧ファイルを書き込めません")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
