"""ローカルだけで動く Linux 計測ゲスト。ホストの経路やインターフェースに触れない。"""

import asyncio
from contextlib import asynccontextmanager
import lzma
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
PLAYERS = 8
MODULES = [
    "drivers/net/ifb",
    "net/sched/sch_ingress",
    "net/sched/cls_matchall",
    "net/sched/act_mirred",
    "net/sched/sch_netem",
]
INIT = """#!/bin/busybox sh
[ "$$" -eq 1 ] || exit 1
/bin/busybox mount -t devtmpfs devtmpfs /dev
exec </dev/console >/dev/console 2>&1
set -e
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t sysfs sysfs /sys
/bin/busybox uname -r
/bin/busybox ip link set lo up
/bin/busybox insmod /ifb.ko numifbs=1
/bin/busybox ip link set ifb0 up
/bin/busybox insmod /sch_ingress.ko
/bin/busybox insmod /cls_matchall.ko
/bin/busybox insmod /act_mirred.ko
/bin/busybox insmod /sch_netem.ko
exec /bin/bridge "$@"
"""


def binary(name):
    path = shutil.which(name)
    if path is None:
        raise FileNotFoundError(f"{name} が必要です")
    return Path(path)


def module_bytes(base):
    """Debian のバイナリパッケージから対象カーネルのモジュールだけを読む。"""
    for ext in (".ko", ".ko.xz", ".ko.zst"):
        module = base.with_suffix(ext)
        if not module.is_file():
            continue
        if ext == ".ko.xz":
            return lzma.decompress(module.read_bytes())
        if ext == ".ko.zst":
            return subprocess.check_output(["zstd", "-dc", module.resolve()])
        return module.read_bytes()
    raise FileNotFoundError(f"{base}.ko を見つけられません")


def build(directory, modules):
    """読み取り専用の入力から、この実行だけの initramfs を作成する。"""
    root = directory / "root"
    for subdir in ("bin", "proc", "sys", "dev"):
        (root / subdir).mkdir(parents=True)
    (root / "init").write_text(INIT, encoding="utf-8")
    (root / "init").chmod(0o755)
    shutil.copy(binary("busybox"), root / "bin/busybox")
    tc = binary("tc")
    shutil.copy(tc, root / "bin/traffic-control")
    for word in subprocess.check_output(["ldd", tc], text=True).split():
        if word.startswith("/"):
            target = root / word.lstrip("/")
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(word, target)
    for name in MODULES:
        base = modules / "kernel" / name
        (root / f"{base.name}.ko").write_bytes(module_bytes(base))
    subprocess.run([
        "rustc", "--edition=2024", "-O", "-Dwarnings", "-C", "target-feature=+crt-static",
        "-C", "strip=symbols", HERE / "bridge.rs", "-o", root / "bin/bridge",
    ], check=True)
    files = "".join(f"./{path.relative_to(root)}\n" for path in sorted(root.rglob("*")))
    image = directory / "guest.cpio"
    with image.open("wb") as out:
        subprocess.run(["cpio", "--quiet", "-o", "-H", "newc"], input=files.encode(),
                       cwd=root, stdout=out, check=True)
    return image


async def wait_for(proc, marker, log):
    async with asyncio.timeout(60):
        while line := await proc.stdout.readline():
            text = line.decode(errors="replace").strip()
            print(text, file=log, flush=True)
            if text == marker:
                return
    raise RuntimeError(f"ゲストが {marker} の前に終了しました。{log.name} を確認してください")


@asynccontextmanager
async def connection_pairs(kernel, image, loss, seed, log):
    """各試合を別のゲストで実行。仮想 NIC は付けず、専用ソケットで入出力する。"""
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        command = [
            binary("qemu-system-x86_64"), "-machine", "pc,accel=tcg", "-m", "256M",
            "-cpu", "max", "-smp", "1", "-nodefaults", "-no-reboot",
            "-display", "none", "-nic", "none", "-serial", "stdio", "-monitor", "none",
            "-kernel", kernel, "-initrd", image, "-append",
            f"console=ttyS0 quiet panic=-1 rdinit=/init -- {loss} {seed}",
            "-device", "virtio-serial-pci,id=ports",
        ]
        paths = [Path(tmp) / f"{i}.sock" for i in range(1, 2 * PLAYERS + 1)]
        for i, path in enumerate(paths, 1):
            command += [
                "-chardev", f"socket,id=c{i},path={path},server=on,wait=off",
                "-device", f"virtserialport,bus=ports.0,nr={i},chardev=c{i},name=port{i}",
            ]
        proc = await asyncio.create_subprocess_exec(
            *command, stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.STDOUT,
        )
        ports = []
        try:
            await wait_for(proc, "WAITING", log)
            for path in paths:
                ports.append(await asyncio.open_unix_connection(path))
            proc.stdin.write(b"go\n")
            await wait_for(proc, "MEASURE_READY", log)
            yield list(zip(ports[::2], ports[1::2], strict=True))
            proc.stdin.write(b"stats\n")
            await wait_for(proc, "STATS_READ", log)
        finally:
            for _, writer in ports:
                writer.close()
            if proc.returncode is None:
                proc.terminate()
                try:
                    await asyncio.wait_for(proc.wait(), timeout=5)
                except TimeoutError:
                    proc.kill()
                    await proc.wait()
