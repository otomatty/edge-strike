"""ループバックだけを使う試験の入力検証と損失集計。"""

import asyncio
from contextlib import redirect_stderr
import io
import json
import sys
import unittest
import weakref
from unittest.mock import Mock

from realtime_loss import DUEL_PATH, HOST, Circuit, benchmark_path, parse_args, redirect


def offer(candidate, local=True):
    return json.dumps(dict(kind="offer", local=local, sdp="v=0\r\n" + candidate))


class LossTest(unittest.TestCase):
    def test_only_the_duel_protocol_can_claim_the_two_player_port(self):
        path = "/room/dock_1-A/ws?map=duel&tick_hz=60&timer=timeout"
        self.assertIsNotNone(DUEL_PATH.fullmatch(path))
        for bad in [
            "ws://localhost" + path, path + "&other=1",
            path.replace("dock_1-A", ""), path.replace("dock_1-A", "x" * 65),
            path.replace("dock_1-A", "a/b"), path.replace("60", "30"),
            path.replace("duel", "benchmark"), path.replace("timeout", "interval"),
        ]:
            self.assertIsNone(DUEL_PATH.fullmatch(bad))

    def test_timer_and_frequency_only_change_the_benchmark(self):
        base = ["--loss", "3", "--out", "out/unused"]
        self.assertEqual(
            benchmark_path(parse_args(base), "a"),
            "/room/a/ws?tick_hz=30&timer=interval&rays=0&rewind=0",
        )
        for hz in (30, 60):
            for timer in ("interval", "timeout"):
                args = parse_args([*base, "--tick-hz", str(hz), "--timer", timer])
                self.assertEqual(
                    benchmark_path(args, "a"),
                    f"/room/a/ws?tick_hz={hz}&timer={timer}&rays=0&rewind=0",
                )
        duel = parse_args([*base, "--duel"])
        self.assertEqual((duel.tick_hz, duel.timer), (60, "timeout"))
        for invalid in [
            ["--tick-hz", "120"], ["--timer", "other"],
            ["--duel", "--tick-hz", "30"], ["--duel", "--timer", "interval"],
        ]:
            with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()):
                parse_args([*base, *invalid])

    def test_delay_queue_cannot_grow_without_limit(self):
        async def run():
            circuit = Circuit(0, 701, 500)
            circuit.active = True
            circuit.endpoints = [(HOST, 9090), (HOST, 9091)]
            circuit.connection_made(Mock())
            for _ in range(1025):
                circuit.datagram_received(b"1", circuit.endpoints[0])
            circuit.close()
            self.assertEqual(circuit.errors, 1)
            self.assertEqual(circuit.in_flight, 1024)
            self.assertEqual(circuit.counts[0]["dropped"], 0)
            self.assertFalse(circuit.pending)

        asyncio.run(run())

    candidate = "a=candidate:1 1 UDP 1 127.0.0.1 5535 typ host\r\n"

    def test_redirects_one_local_candidate_only(self):
        replaced, addr = redirect(offer(self.candidate), "offer", 3232)
        self.assertEqual(addr, (HOST, 5535))
        self.assertEqual(json.loads(replaced)["sdp"], "v=0\r\n" + self.candidate.replace("5535", "3232"))
        second = self.candidate.replace(" 1 UDP", " 2 UDP")
        twin, _ = redirect(offer(self.candidate + second), "offer", 3232)
        self.assertEqual(json.loads(twin)["sdp"].count("3232"), 2)
        for message in [
            offer(second),
            offer(self.candidate + second.replace("5535", "5536")),
            offer(""),
            offer(self.candidate * 2),
            offer(self.candidate.replace(HOST, "192.0.2.1")),
            offer(self.candidate.replace("UDP", "TCP")),
            offer(self.candidate.replace("5535", "53")),
            offer(self.candidate, local=False),
        ]:
            with self.assertRaises(ValueError):
                redirect(message, "offer", 3232)

    def test_before_ready_and_both_directions(self):
        circuit = Circuit(100, 1)
        source, dest = (HOST, 5000), (HOST, 5001)
        circuit.endpoints = [source, dest]
        transport = Mock()
        circuit.connection_made(transport)
        circuit.datagram_received(b"setup", source)
        transport.sendto.assert_called_once_with(b"setup", dest)
        circuit.active = True
        circuit.datagram_received(b"up", source)
        circuit.datagram_received(b"down", dest)
        circuit.datagram_received(b"unknown", (HOST, 5002))
        self.assertEqual(transport.sendto.call_count, 1)
        self.assertEqual(circuit.counts, [{"received": 1, "dropped": 1}] * 2)

    def test_delay_starts_after_ready_and_does_not_count_pending_as_loss(self):
        async def run():
            circuit = Circuit(0, 701, 5)
            source, dest = (HOST, 5000), (HOST, 5001)
            circuit.endpoints = [source, dest]
            transport = Mock()
            circuit.connection_made(transport)
            circuit.datagram_received(b"setup", source)
            transport.sendto.assert_called_once_with(b"setup", dest)
            circuit.active = True
            circuit.datagram_received(b"x", source)
            self.assertEqual(transport.sendto.call_count, 1)
            await asyncio.sleep(0.02)
            transport.sendto.assert_called_with(b"x", dest)
            circuit.datagram_received(b"end", dest)
            self.assertEqual(circuit.bytes, [1, 3])
            circuit.close()
            await asyncio.sleep(0.02)
            self.assertEqual(circuit.in_flight, 1)
            self.assertFalse(circuit.pending)
            self.assertEqual(transport.sendto.call_count, 2)
            self.assertEqual(circuit.counts[1]["dropped"], 0)

        asyncio.run(run())

    @unittest.skipUnless(sys.implementation.name == "cpython", "参照カウントによる解放を確認する")
    def test_delivered_datagram_does_not_keep_circuit_alive_until_gc(self):
        import gc

        # 循環参照の自動回収に頼らず、送信済みのタイマーから回線への参照が外れることを調べる。
        if gc.isenabled():
            self.addCleanup(gc.enable)
            gc.disable()

        async def run():
            delivered = asyncio.Event()
            transport = Mock()
            transport.sendto.side_effect = lambda *_: delivered.set()
            circuit = Circuit(0, 701, 1)
            circuit.active = True
            circuit.endpoints = [(HOST, 5000), (HOST, 5001)]
            circuit.connection_made(transport)
            circuit.datagram_received(b"up", circuit.endpoints[0])
            await asyncio.wait_for(delivered.wait(), timeout=5)
            transport.sendto.assert_called_once_with(b"up", circuit.endpoints[1])
            self.assertFalse(circuit.pending)
            circuit.close()
            ref = weakref.ref(circuit)
            del circuit
            self.assertIsNone(ref())

        asyncio.run(run())

    def test_seed_is_reproducible_across_directions(self):
        def run(extra):
            circuit = Circuit(3, 701)
            circuit.active = True
            circuit.endpoints = [(HOST, 5001), (HOST, 5002)]
            circuit.connection_made(Mock())
            for _ in range(1000):
                circuit.datagram_received(b"up", circuit.endpoints[0])
                if extra:
                    circuit.datagram_received(b"down", circuit.endpoints[1])
            return circuit.counts[0]

        self.assertEqual(run(True), run(False))
        self.assertGreater(run(True)["dropped"], 0)


if __name__ == "__main__":
    unittest.main()
