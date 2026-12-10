"""Gemini API でコンセプト画像とテクスチャ参照を生成する。"""

from io import BytesIO

from common import full_prompt, run_cli


def build_request(item):
    prompt = full_prompt(item)
    return {
        "model": item["model"],
        "input": [{"type": "text", "text": prompt}],
        "response_format": {
            "type": "image", "mime_type": "image/png",
            "aspect_ratio": item["aspect_ratio"], "image_size": item["image_size"],
        },
    }, prompt


def convert(item, media, output):
    from PIL import Image

    with Image.open(BytesIO(media.data), formats=["PNG"]) as image:
        image.load()
        limit = item.get("max_long_edge", 2048)
        resized = max(image.size) > limit
        if resized:
            image.thumbnail((limit, limit), Image.Resampling.LANCZOS)
        if output.suffix == ".webp":
            image.save(output, format="WEBP", quality=90, method=6)
        elif resized:
            image.save(output, format="PNG")
        else:
            output.write_bytes(media.data)
        return {"width": image.width, "height": image.height, "mime_type": media.mime_type}, None


def main(argv=None, **kwargs):
    return run_cli("image", 300, build_request, convert, argv, **kwargs)


if __name__ == "__main__":
    raise SystemExit(main())
