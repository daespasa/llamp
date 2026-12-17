"""One ordered, asynchronous channel to the local Rust process."""

import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from widgets import ROOT, GLib


class Engine:
    def __init__(self, base=None):
        self.base = (
            Path(base or os.getenv("XDG_DATA_HOME") or Path.home() / ".local/share")
            / "termy"
        )
        self.binary = ROOT / "target/release/termy-core"
        self.pool = ThreadPoolExecutor(max_workers=1, thread_name_prefix="termy")
        self.child = None
        self.closed = False

    def send(self, message):
        if not self.child or self.child.poll() is not None:
            self.base.mkdir(mode=0o700, parents=True, exist_ok=True)
            self.child = subprocess.Popen(
                [self.binary, self.base / "commands.sqlite3"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                umask=0o077,
            )
        self.child.stdin.write(json.dumps(message) + "\n")
        self.child.stdin.flush()
        result = json.loads(self.child.stdout.readline())
        if isinstance(result, dict) and result.get("error"):
            raise OSError("SQLite")
        return result

    def ask(self, op, callback=None, **args):
        if self.closed:
            return

        def job():
            try:
                result = self.send(dict(op=op, **args))
            except (OSError, ValueError):
                result = None
            if callback:
                GLib.idle_add(lambda: (not self.closed and callback(result), False)[1])

        self.pool.submit(job)

    def close(self):
        self.closed = True

        def end():
            if self.child:
                self.child.stdin.close()
                self.child.wait()
                self.child.stdout.close()

        self.pool.submit(end)
        self.pool.shutdown(wait=False)
