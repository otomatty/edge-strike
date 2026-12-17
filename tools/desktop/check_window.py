"""配布用 ZIP のゲーム画面を、検査専用の Xvfb で確認する。"""
import os
from pathlib import Path
import subprocess
import sys
import time


def game_window(game: subprocess.Popen) -> str:
    deadline = time.monotonic() + 35
    while time.monotonic() < deadline:
        if game.poll() is not None:
            raise RuntimeError(f"ウィンドウ作成前にクライアントが終了しました ({game.returncode})")
        result = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--pid", str(game.pid)],
            stdout=subprocess.PIPE, text=True, timeout=3,
        )
        if result.returncode == 0 and result.stdout.strip():
            return result.stdout.splitlines()[0]
        # 表示中のウィンドウがまだないとき、search は 1 を返す。
        if result.returncode != 1:
            result.check_returncode()
        time.sleep(0.25)
    raise TimeoutError("クライアントのウィンドウを確認できませんでした")


def inspect_title(game: subprocess.Popen) -> None:
    # Xvfb にはウィンドウマネージャーがないので、起動したゲームにだけフォーカスを渡す。
    window = game_window(game)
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
    runtime = Path.cwd() / "window-runtime"
    runtime.mkdir(mode=0o700)
    env["XDG_RUNTIME_DIR"] = str(runtime)
    # 描画ハードウェアのない Linux ランナーでは Mesa のソフトウェア描画を使う。
    drivers = sorted(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
    if drivers:
        env["VK_DRIVER_FILES"] = str(drivers[0])
    env["WGPU_BACKEND"] = "vulkan"
    env["LP_NUM_THREADS"] = "2"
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
