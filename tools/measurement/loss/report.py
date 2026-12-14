"""ウォームアップ 0 秒のボット CSV と tc の最終カウンターを照合する。"""
import csv
from collections import Counter
import math
from pathlib import Path
import re

from guest import PLAYERS

THRESHOLD_MS = 200


def packet_counts(log, loss, seed):
    settings = re.findall(
        r"qdisc netem [^\n]*?delay ([\d.]+)ms(?: loss ([\d.]+)%)? seed (\d+)", log
    )
    if [(float(d), float(p or 0), int(s)) for d, p, s in settings] != [(20, loss, seed)] * 2:
        raise ValueError("tc の遅延・損失率・シードが指定と一致しません")
    counters = re.findall(r"Sent\s+\d+ bytes (\d+) pkt \(dropped (\d+),", log)
    if "STATS_READ" not in log or len(counters) != 2 or counters[0] != ("0", "0"):
        raise ValueError("tc の開始・終了カウンターを確認できません")
    sent, dropped = map(int, counters[1])
    if sent == 0 or (loss > 0) != (dropped > 0):
        raise ValueError("指定した損失条件と tc のカウンターが一致しません")
    return sent, dropped


def summarize(rows, seconds):
    connected, finished, snapshots = Counter(), Counter(), Counter()
    starts, ends = Counter(), Counter()
    elapsed = Counter()
    last_server_time = {}
    server_gaps = []
    intervals, gaps, stalls = [], [], []
    affected = set()
    for row in rows:
        bot = int(row["bot"])
        kind = row["kind"]
        if kind == "connected":
            connected[bot] += 1
        elif kind == "closed" and row["detail"] == "計測終了":
            finished[bot] += 1
        elif kind == "error" or kind == "closed":
            raise ValueError(f"ボット {bot} が計測を完了していません")
        elif kind == "snapshot":
            snapshots[bot] += 1
            if bool(row["interval_ms"]) != (snapshots[bot] > 1):
                raise ValueError("初回を除く全ての受信間隔が必要です")
            previous = last_server_time.get(bot)
            last_server_time[bot] = int(row["server_time_ms"])
        elif kind == "gap_at_start":
            starts[bot] += 1
        elif kind == "gap_at_end":
            ends[bot] += 1
        if kind in ("gap_at_start", "gap_at_end") and not row["interval_ms"]:
            raise ValueError("計測の両端に受信間隔が必要です")
        if kind not in ("snapshot", "gap_at_start", "gap_at_end") or not row["interval_ms"]:
            continue
        gap = float(row["interval_ms"])
        end = float(row["t_ms"])
        if not math.isfinite(gap) or gap < 0 or not math.isfinite(end) or end < gap:
            raise ValueError("受信間隔または時刻が不正です")
        elapsed[bot] += gap
        if kind == "snapshot":
            intervals.append(gap)
        gaps.append(gap)
        if gap > THRESHOLD_MS:
            affected.add(bot)
            stalls.extend(((end - gap, 1, bot), (end, -1, bot)))
            if kind == "snapshot":
                # 端末間で時計を引き算せず、同じボットで連続する 2 配信の時刻差を見る。
                server_gaps.append(last_server_time[bot] - previous)
    expected = Counter(range(PLAYERS))
    if snapshots.keys() != expected.keys() or any(
        counts != expected for counts in (connected, finished, starts, ends)
    ):
        raise ValueError("全員の接続・受信・正常終了を確認できません")
    for bot, count in snapshots.items():
        # CSV は小数点以下 3 桁。各区間の丸め幅まで許容し、途中の行の欠落も検出する。
        if abs(elapsed[bot] - seconds * 1000) > (count + 1) * 0.0005 + 1e-7:
            raise ValueError(f"ボット {bot} の受信間隔の合計が計測時間と一致しません")
    if not intervals:
        raise ValueError("受信間隔の標本がありません")

    # CSV の丸めで連続する停止が重なっても同じボットは一度だけ数える。
    concurrent = Counter()
    peak = 0
    for _, change, bot in sorted(stalls):
        concurrent[bot] += change
        peak = max(peak, sum(n > 0 for n in concurrent.values()))
    intervals.sort()
    return {
        "p99_ms": intervals[math.ceil(len(intervals) * 0.99) - 1],
        "max_ms": max(gaps),
        "stalls": len(stalls) // 2,
        "affected_bots": len(affected),
        "overlapping_bots": peak,
        "boundary_stalls": len(stalls) // 2 - len(server_gaps),
        "max_server_gap_on_stall_ms": max(server_gaps, default=None),
        "stalls_with_server_gap_over_200": sum(gap > THRESHOLD_MS for gap in server_gaps),
        "snapshot_percent": round(100 * snapshots.total() / (seconds * 30 * PLAYERS), 2),
    }


def analyze(prefix: Path, loss, seed, seconds):
    sent, dropped = packet_counts(prefix.with_suffix(".vm").read_text(encoding="utf-8"), loss, seed)
    with prefix.with_suffix(".csv").open(encoding="utf-8", newline="") as source:
        return {
            "seed": seed,
            "target_loss": loss,
            "duration_seconds": seconds,
            "delivered": sent,
            "dropped": dropped,
            "actual_loss_percent": round(100 * dropped / (sent + dropped), 3),
            **summarize(csv.DictReader(source), seconds),
        }
