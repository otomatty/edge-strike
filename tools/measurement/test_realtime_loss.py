"""ループバックだけを使う試験の入力検証と損失集計。"""

import json
import unittest
from unittest.mock import Mock

from realtime_loss import HOST, Circuit, redirect


def offer(candidate, local=True):
    return json.dumps(dict(kind="offer", local=local, sdp="v=0\r\n" + candidate))


class LossTest(unittest.TestCase):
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
