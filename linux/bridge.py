"""One-shot discovery through the shared Rust modules."""

import json
import subprocess
from pathlib import Path

HELPER = Path(__file__).resolve().parent / "target/release/llamp-discovery"


def request(op, **args):
    raw = subprocess.check_output(
        [HELPER],
        input=json.dumps(dict(op=op, **args)).encode(),
        timeout=12,
        stderr=subprocess.DEVNULL,
    )
    return json.loads(raw)
