import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from client_watchdog import ClientWatchdog


class ClientWatchdogTest(unittest.TestCase):
    def test_growth_at_first_poll_after_old_deadline_is_accepted(self):
        client = Mock()
        client.poll.return_value = None
        with tempfile.TemporaryDirectory() as directory:
            journal = Path(directory) / "heartbeat.log"
            journal.write_text("initial\n", encoding="utf-8")
            watch = ClientWatchdog(client, journal, timeout=1, poll_interval=0.6)
            ticks = iter(range(3))

            def wait(_):
                tick = next(ticks)
                if tick == 1:
                    with journal.open("a", encoding="utf-8") as output:
                        output.write("heartbeat\n")
                return tick == 2

            with patch.object(watch._closed, "wait", side_effect=wait), patch(
                "client_watchdog.time.monotonic", side_effect=[0, 0.6, 1.2]
            ):
                watch._watch()
            client.terminate.assert_not_called()
            self.assertFalse(watch.expired.is_set())

    def start_child(self):
        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
        self.addCleanup(self.stop_child, child)
        return child

    @staticmethod
    def stop_child(child):
        if child.poll() is None:
            child.terminate()
        child.wait(timeout=5)

    def test_expiry_terminates_only_the_original_child(self):
        stalled = self.start_child()
        unrelated = self.start_child()
        with tempfile.TemporaryDirectory() as directory:
            journal = Path(directory) / "heartbeat.log"
            journal.write_text("initial\n", encoding="utf-8")
            with ClientWatchdog(stalled, journal, timeout=0.25, poll_interval=0.03) as watch:
                self.assertTrue(watch.expired.wait(3))
                stalled.wait(timeout=5)
                self.assertIsNone(unrelated.poll())

    def test_append_extends_deadline_and_normal_close_does_not_signal(self):
        child = self.start_child()
        with tempfile.TemporaryDirectory() as directory:
            journal = Path(directory) / "heartbeat.log"
            journal.write_text("initial\n", encoding="utf-8")
            with ClientWatchdog(child, journal, timeout=0.4, poll_interval=0.03) as watch:
                for _ in range(7):
                    with journal.open("a", encoding="utf-8") as output:
                        output.write("heartbeat\n")
                    time.sleep(0.1)
            self.assertFalse(watch.expired.is_set())
            self.assertIsNone(child.poll())


if __name__ == "__main__":
    unittest.main()
