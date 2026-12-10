"""Gemini API でアナウンス音声を合成する。"""

from io import BytesIO
import math
from struct import iter_unpack
import wave

from common import ToolError, inspect_audio, run_cli, run_command


def build_request(item):
    spoken = {name: item[name] for name in ("text", "style", "voice")}
    return {
        "model": item["model"],
        "input": [{"type": "user_input", "content": [{
            "type": "text", "text": spoken["text"],
            "annotations": [{"type": "speech_metadata", "style": spoken["style"]}],
        }]}],
        "response_format": {"type": "audio"},
        "generation_config": {"speech_config": [{"voice": spoken["voice"]}]},
    }, spoken


def inspect_wav(data):
    try:
        with wave.open(BytesIO(data), "rb") as source:
            frames = source.getnframes()
            rate = source.getframerate()
            channels = source.getnchannels()
            if not frames or source.getsampwidth() != 2:
                raise ToolError("合成音声は 16 bit PCM の WAV である必要があります")
            samples = source.readframes(frames)
    except (wave.Error, EOFError):
        raise ToolError("合成音声の WAV を読み込めません") from None
    if len(samples) != frames * channels * 2:
        raise ToolError("合成音声の WAV が途中で途切れています")
    peak = sum_squares = 0
    for (sample,) in iter_unpack("<h", samples):
        peak = max(peak, abs(sample))
        sum_squares += sample * sample
    return {
        "duration_seconds": frames / rate, "sample_rate": rate, "channels": channels,
        "peak_amplitude": peak, "rms": math.sqrt(sum_squares / (frames * channels)),
        "max_volume_dbfs": 20 * math.log10(peak / 32768) if peak else None,
    }


def convert(item, media, output):
    source_measurements = inspect_wav(media.data)
    original = output.with_suffix(".wav")
    original.write_bytes(media.data)
    run_command([
        "ffmpeg", "-nostdin", "-v", "error", "-i", str(original), "-map", "0:a:0",
        "-c:a", "libvorbis", "-q:a", "5", str(output),
    ])
    return {**inspect_audio(output), "source_wav": source_measurements}, None


def main(argv=None, **kwargs):
    return run_cli("speech", 120, build_request, convert, argv, **kwargs)


if __name__ == "__main__":
    raise SystemExit(main())
