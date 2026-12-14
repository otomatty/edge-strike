import unittest

from guest import PLAYERS
from report import packet_counts, summarize


def row(bot, kind, gap="", time="0", detail=""):
    return {
        "bot": bot, "kind": kind, "interval_ms": gap, "t_ms": time,
        "server_time_ms": "0", "detail": detail,
    }


def complete_run(overrides=None):
    # 先頭と末尾の数字は、最初の配信までと最後の配信からの時間。
    for bot in range(PLAYERS):
        start, *gaps, end = (overrides or {}).get(bot, [100] * 10)
        yield row(bot, "connected")
        yield row(bot, "gap_at_start", str(start), str(start))
        yield row(bot, "snapshot", time=str(start))
        now = start
        for gap in gaps:
            now += gap
            yield row(bot, "snapshot", str(gap), str(now))
        yield row(bot, "gap_at_end", str(end), str(now + end))
        yield row(bot, "closed", time=str(now + end), detail="計測終了")


class ReportTest(unittest.TestCase):
    def test_start_end_and_overlapping_stalls_are_distinct_from_p99(self):
        result = summarize(complete_run({
            0: [300, 200, 500],
            1: [241, 200, 200, 200, 159],
        }), 1)
        self.assertEqual(result["p99_ms"], 200)
        self.assertEqual(result["max_ms"], 500)
        self.assertEqual(result["stalls"], 3)
        self.assertEqual(result["affected_bots"], 2)
        self.assertEqual(result["overlapping_bots"], 2)
        self.assertEqual(result["boundary_stalls"], 3)
        self.assertIsNone(result["max_server_gap_on_stall_ms"])

    def test_server_interval_uses_the_same_two_snapshots_for_each_bot(self):
        rows = list(complete_run({0: [100, 300, 300, 100, 200]}))
        for r, timestamp in zip(rows[2:6], [5000, 5033, 5250, 5600], strict=True):
            r["server_time_ms"] = str(timestamp)
        result = summarize(rows, 1)
        self.assertEqual(result["stalls"], 2)
        self.assertEqual(result["boundary_stalls"], 0)
        self.assertEqual(result["max_server_gap_on_stall_ms"], 217)
        self.assertEqual(result["stalls_with_server_gap_over_200"], 1)

    def test_percentile_uses_nearest_rank_and_stop_threshold_is_strict(self):
        gaps = [150] + [33] * 100 + [200, 200.001, 149.999]
        rows = complete_run({i: gaps for i in range(PLAYERS)})
        result = summarize(rows, 4)
        self.assertEqual(result["p99_ms"], 200)
        self.assertEqual(result["stalls"], PLAYERS)

    def test_disconnected_or_incomplete_runs_never_pass(self):
        rows = list(complete_run())
        for invalid in [
            rows[:-1], rows[1:], rows[:1] + rows[2:], rows + [row(0, "error")],
            rows + [row(0, "closed", detail="途中切断")],
            [r for r in rows if not (r["kind"] == "snapshot" and r["bot"] == 4)],
            rows + [row(0, "snapshot", "NaN")],
            rows + [row(0, "snapshot", "0", "NaN")],
        ]:
            with self.assertRaises(ValueError):
                summarize(invalid, 1)

    def test_missing_middle_row_or_interval_is_detected(self):
        rows = list(complete_run())
        with self.assertRaises(ValueError):
            summarize(rows[:5] + rows[6:], 1)
        rows[5]["interval_ms"] = ""
        with self.assertRaises(ValueError):
            summarize(rows, 1)

    def test_drop_counters_must_match_the_requested_conditions(self):
        config = "qdisc netem 8001: root refcnt 2 limit 1000 delay 20ms loss 3% seed 701\n"
        start = config + "Sent 0 bytes 0 pkt (dropped 0, overlimits 0 requeues 0)\n"
        end = config + "Sent 4900 bytes 97 pkt (dropped 3, overlimits 0 requeues 0)\nSTATS_READ"
        log = start + end
        self.assertEqual(packet_counts(log, 3, 701), (97, 3))
        zero = log.replace("dropped 3", "dropped 0").replace(" loss 3%", "")
        self.assertEqual(packet_counts(zero, 0, 701), (97, 0))
        for invalid in [
            start, end, log.replace("dropped 3", "dropped 0"), log.replace("3%", "5%"),
            log.replace("20ms", "10ms"), log.replace("701", "702"),
        ]:
            with self.assertRaises(ValueError):
                packet_counts(invalid, 3, 701)
        with self.assertRaises(ValueError):
            packet_counts(log.replace(" loss 3%", ""), 0, 701)
