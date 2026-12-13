"""ビルド済みの実行ファイルと必要な素材を ZIP にまとめる。"""
from pathlib import Path
import argparse
import zipfile


def package(binary, archive):
    root = Path(__file__).resolve().parents[2]
    assets = root / "assets"
    files = [root / "client" / "README.md",
             assets / "weapons/ar_kite_lod0.glb",
             assets / "audio/voice/ann_match_start.ogg",
             assets / "audio/voice/ann_ten_seconds.ogg",
             assets / "audio/music/jingle_defeat.ogg",
             assets / "audio/music/jingle_victory.ogg"]
    files.extend(sorted((assets / "desktop").glob("*.ogg")))
    files.append(assets / "desktop/port.png")
    files.extend(sorted((assets / "props").glob("*_lod?.glb")))
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=5) as out:
        out.write(binary, "edge-strike/" + binary.name)
        for path in files:
            rel = path.relative_to(root) if path.suffix != ".md" else Path("README.md")
            out.write(path, "edge-strike/" + rel.as_posix())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    package(args.binary, args.archive)
