"""Bound application stalls for an already-started private thin client."""

import subprocess
import threading
import time
from pathlib import Path


class ClientWatchdog:
    def __init__(
        self,
        client: subprocess.Popen,
        journal: Path,
        timeout: float = 10,
        poll_interval: float = 0.25,
    ):
        if not 0 < poll_interval < timeout <= 30:
            raise ValueError("heartbeat requires a bounded timeout and poll interval")
        initial = journal.stat()
        if not journal.is_file() or not initial.st_size:
            raise ValueError("initial client heartbeat required")
        self._client = client
        self._journal = journal
        self._initial = initial
        self._timeout = timeout
        self._poll_interval = poll_interval
        self._closed = threading.Event()
        self.expired = threading.Event()
        self._thread = threading.Thread(target=self._watch, daemon=True)

    def __enter__(self):
        self._thread.start()
        return self

    def __exit__(self, *_):
        self._closed.set()
        self._thread.join(timeout=self._poll_interval + 1)
        if self._thread.is_alive():
            raise TimeoutError("own client heartbeat watchdog did not stop")

    def _watch(self):
        identity = (self._initial.st_dev, self._initial.st_ino)
        length = self._initial.st_size
        deadline = time.monotonic() + self._timeout
        while not self._closed.wait(self._poll_interval):
            if self._client.poll() is not None:
                return
            now = time.monotonic()
            try:
                current = self._journal.stat()
            except OSError:
                current = None
            if current is not None and (current.st_dev, current.st_ino) == identity and current.st_size > length:
                length = current.st_size
                deadline = now + self._timeout
            if now >= deadline:
                self.expired.set()
                # Use the original Popen handle. A PID read from a file, process
                # list or cluster inventory is never a signal target.
                try:
                    self._client.terminate()
                except ProcessLookupError:
                    pass
                return
