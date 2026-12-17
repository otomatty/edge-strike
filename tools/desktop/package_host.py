"""ローカル対戦の中継と試合サーバーを梱包し、展開した環境で1対1と2対2の入室を確認する。"""
import argparse
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import zipfile

from package import ROOT

FOLDER = "edge-strike-local"
WORKER = ("tools/ci/match.capnp", "server-do/build/index.js", "server-do/build/index_bg.wasm")


def check(host: Path) -> None:
    # 展開先以外を作業フォルダーにして、同梱したファイルだけで起動できることを確認する。
    with tempfile.TemporaryDirectory() as cwd:
        result = subprocess.run(
            [str(host.resolve()), "--check"], cwd=cwd, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=80,
        )
    if result.returncode != 0:
        message = result.stdout.decode(errors="replace")[-2000:]
        if os.environ.get("GITHUB_ACTIONS") == "true":
            message = message.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
            print(f"::error::対戦の開始に失敗しました。{message}", flush=True)
        raise RuntimeError(f"1対1または2対2の入室を確認できませんでした。\n{message}")


def package(target: Path, runtime: Path, archive: Path, *, root: Path = ROOT) -> None:
    ext = ".exe" if os.name == "nt" else ""
    tools = root / "tools/desktop"
    binaries = {
        f"edge-host{ext}": target / f"edge-host{ext}",
        f"edge-relay{ext}": target / f"edge-relay{ext}",
        f"workerd{ext}": runtime,
    }
    files = {
        **binaries,
        "README.md": tools / "local-match.md",
        "LICENSE-workerd.txt": tools / "LICENSE-workerd.txt",
        **{name: root / name for name in WORKER},
    }
    for path in files.values():
        if not path.is_file():
            raise FileNotFoundError(path)
        if path.resolve() == archive.resolve() or path.stat().st_size == 0:
            raise ValueError(f"入力ファイルが不正です {path}")
    with tempfile.TemporaryDirectory(dir=archive.parent) as temp:
        staging = Path(temp) / "host.zip"
        with zipfile.ZipFile(staging, "w", zipfile.ZIP_DEFLATED, compresslevel=5) as bundle:
            for name, source in files.items():
                bundle.write(source, f"{FOLDER}/{name}")
        with zipfile.ZipFile(staging) as bundle:
            bundle.extractall(temp)
            folder = Path(temp) / FOLDER
            if not ext:
                for name in binaries:
                    if not (bundle.getinfo(f"{FOLDER}/{name}").external_attr >> 16) & stat.S_IXUSR:
                        raise ValueError(f"実行権限がありません {name}")
                    (folder / name).chmod(0o700)
        check(folder / f"edge-host{ext}")
        staging.replace(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="ビルド済みの中継と起動プログラムのフォルダー")
    parser.add_argument("runtime", type=Path, help="workerd のネイティブ実行ファイル")
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    package(args.target, args.runtime, args.archive)
