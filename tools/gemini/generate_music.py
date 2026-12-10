"""Gemini API で音楽を生成し、指定に応じて切り出す。"""

from common import full_prompt, inspect_audio, run_cli, run_command


def build_request(item):
    prompt = full_prompt(item)
    return {"model": item["model"], "input": prompt}, prompt


def convert(item, media, output):
    trim = item.get("trim")
    if trim is None and output.suffix == ".mp3":
        output.write_bytes(media.data)
        return inspect_audio(output), None

    original = output.with_suffix(".full.mp3")
    original.write_bytes(media.data)
    args = ["ffmpeg", "-nostdin", "-v", "error"]
    if trim is not None:
        args += ["-ss", str(float(trim["start"]))]
    args += ["-i", str(original), "-map", "0:a:0"]
    if trim is not None:
        duration = float(trim["duration"])
        fade = float(trim["fade_out"])
        args += ["-t", str(duration)]
        if fade:
            args += ["-af", f"afade=t=out:st={duration - fade}:d={fade}"]
    if output.suffix == ".ogg":
        args += ["-c:a", "libvorbis", "-q:a", "5"]
    else:
        args += ["-c:a", "libmp3lame"]
    run_command([*args, str(output)])
    return inspect_audio(output), original if trim is not None else None


def main(argv=None, **kwargs):
    return run_cli("music", 300, build_request, convert, argv, **kwargs)


if __name__ == "__main__":
    raise SystemExit(main())
