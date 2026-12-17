"""ビルド済みの実行ファイルと必要な素材を ZIP にまとめる。"""
import argparse
from pathlib import Path
import stat
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
PROPS = (
    "barrier_concrete", "container_steel", "crate_wood",
    "drum_metal", "sandbag_wall", "wall_concrete",
)
SOUNDS = ("click", "hit", "menu", "play", "point", "pulse", "reload", "step")
# 開発用の素材を混入させず、欠落を検知できるように収録対象を列挙する。
ASSETS = (
    "weapons/ar_kite_lod0.glb",
    "weapons/ar_kite_lod1.glb",
    *(f"textures/kite/{kind}{suffix}.ktx2"
      for kind in ("color", "normal", "orm") for suffix in ("", "_high")),
    "audio/voice/ann_match_start.ogg",
    "audio/voice/ann_ten_seconds.ogg",
    "audio/music/jingle_defeat.ogg",
    "audio/music/jingle_victory.ogg",
    "desktop/port.png",
    "textures/harbor/sky.ktx2",
    "textures/harbor/irradiance.ktx2",
    "textures/harbor/reflection.ktx2",
    "textures/harbor/marks.ktx2",
    *(f"textures/harbor/{surface}_{kind}.ktx2"
      for surface in ("quay", "wall", "steel", "freight", "timber", "canvas")
      for kind in ("color", "normal", "orm")),
    *(f"desktop/{sound}.ogg" for sound in SOUNDS),
    *(f"props/{prop}_lod{level}.glb" for prop in PROPS for level in range(3)),
)
SIGNATURES = {
    ".glb": b"glTF", ".ogg": b"OggS", ".png": b"\x89PNG\r\n\x1a\n",
    ".ktx2": b"\xabKTX 20\xbb\r\n\x1a\n",
}


def validate(path: Path) -> None:
    """Git LFS のポインターや空ファイルを配布しない。"""
    if not path.is_file():
        raise FileNotFoundError(path)
    signature = SIGNATURES.get(path.suffix)
    with path.open("rb") as source:
        header = source.read(104)
    if not header or (signature and not header.startswith(signature)):
        raise ValueError(f"素材またはファイルが不正です: {path}")
    if path.suffix == ".ktx2":
        # 港の KTX2 は最大解像度のデータが末尾。先頭のレベル索引で切り詰めを検出。
        offset = int.from_bytes(header[80:88], "little")
        size = int.from_bytes(header[88:96], "little")
        if offset < 104 or not size or offset + size != path.stat().st_size:
            raise ValueError(f"KTX2 のファイル長が一致しません: {path}")
    if path.suffix == ".glb" and int.from_bytes(header[8:12], "little") != path.stat().st_size:
        raise ValueError(f"GLB のファイル長が一致しません: {path}")


def smoke_test(archive: Path, executable: str, directory: Path) -> None:
    # この処理で直前に作った ZIP を展開し、CRC と起動時の依存関係を確かめる。
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(directory)
        mode = bundle.getinfo(executable).external_attr >> 16
    program = directory / executable
    if program.suffix != ".exe":
        if not mode & stat.S_IXUSR:
            raise ValueError("Linux 用の実行ファイルに実行権限がありません")
        program.chmod(0o700)
    result = subprocess.run(
        [str(program.resolve()), "--help"], cwd=directory,
        check=True, capture_output=True, timeout=30,
    )
    if b"--preset" not in result.stdout or b"--assets" not in result.stdout:
        raise ValueError("クライアントの起動オプションを確認できません")


def package(binary: Path, archive: Path, *, root: Path = ROOT, smoke: bool = False) -> None:
    if binary.name not in ("edge-client", "edge-client.exe"):
        raise ValueError(f"対象外の実行ファイルです: {binary}")
    files = {
        binary.name: binary,
        "README.md": root / "client/README.md",
        **{f"assets/{name}": root / "assets" / name for name in ASSETS},
    }
    for path in files.values():
        if archive.resolve() == path.resolve():
            raise ValueError(f"入力と出力のパスが同じです: {path}")
        validate(path)
    # 検査に失敗した場合は前の配布物を残す。
    with tempfile.TemporaryDirectory(dir=archive.parent) as tmp:
        staging = Path(tmp) / "game.zip"
        with zipfile.ZipFile(staging, "w", zipfile.ZIP_DEFLATED, compresslevel=5) as out:
            for name, path in files.items():
                out.write(path, f"edge-strike/{name}")
        if smoke:
            smoke_test(staging, f"edge-strike/{binary.name}", Path(tmp) / "unpacked")
        staging.replace(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--smoke-test", action="store_true", help="展開後に --help で起動する")
    args = parser.parse_args()
    package(args.binary, args.archive, smoke=args.smoke_test)
