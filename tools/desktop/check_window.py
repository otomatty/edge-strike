"""配布用 ZIP のゲーム画面を、検査専用の Xvfb で確認する。"""
import os
from pathlib import Path
import subprocess
import sys
import time


def inspect_title(game: subprocess.Popen) -> None:
    # Xvfb にはウィンドウマネージャーがないので、起動したゲームにだけフォーカスを渡す。
    window = subprocess.check_output([
        "xdotool", "search", "--sync", "--onlyvisible", "--all",
        "--pid", str(game.pid), "--name", "^edge-strike$",
    ], text=True, timeout=35).splitlines()[0]
    subprocess.run(["xdotool", "windowfocus", "--sync", window], check=True, timeout=5)
    deadline = time.monotonic() + 50
    while time.monotonic() < deadline:
        if game.poll() is not None:
            raise RuntimeError(f"描画前にクライアントが終了しました ({game.returncode})")
        # 縮小した画面の色数で、空のウィンドウや文字だけの状態を除く。
        pixels = subprocess.check_output([
            "import", "-silent", "-window", window, "-resize", "96x54!",
            "-depth", "8", "rgb:-",
        ], timeout=5)
        colors = {pixels[i:i + 3] for i in range(0, len(pixels), 3)}
        if len(pixels) == 96 * 54 * 3 and len(colors) > 1200:
            break
        time.sleep(0.5)
    else:
        raise TimeoutError("タイトル背景を確認できませんでした")

    # 先頭の上は QUIT。画面が更新され、キーボード入力で正常終了することも確認する。
    subprocess.run([
        "xdotool", "key", "--delay", "300", "Up", "Return",
    ], check=True, timeout=5)
    status = game.wait(timeout=15)
    if status != 0:
        raise RuntimeError(f"ゲームの終了コードが不正です ({status})")


def check_window(program: str) -> None:
    if os.environ.get("XAUTHORITY") != str(Path.cwd() / "window-test.auth"):
        raise RuntimeError("package.py --window-test 経由で起動してください")
    # Wayland のセッションから起動した場合にもテスト専用の X11 を選ぶ。
    env = os.environ.copy()
    env.pop("WAYLAND_DISPLAY", None)
    env.pop("WAYLAND_SOCKET", None)
    with subprocess.Popen([
        program, "--preset", "low", "--width", "960", "--height", "540",
        "--fps-limit", "30",
    ], env=env) as game:
        try:
            inspect_title(game)
        finally:
            if game.poll() is None:
                game.terminate()
                try:
                    game.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    game.kill()


if __name__ == "__main__":
    check_window(sys.argv[1])
