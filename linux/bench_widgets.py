"""Measure compact UI operations in an extracted package and isolated Xvfb."""
import json
import os
from pathlib import Path
import statistics
import sys
import time

import psutil

if not os.environ.get("TERMY_XVFB_TEST") or not os.environ.get("DISPLAY"):
    raise SystemExit("Use compare-widgets.sh")
package = Path(sys.argv[1]).resolve()
if not (package / "compact_terminal.py").is_file():
    raise SystemExit("Expected an extracted compact package")
sys.path.insert(0, str(package))
from terminal import Terminal
from widgets import quota_widget


def sample(label, operation, count):
    process = psutil.Process()
    results = []
    for _ in range(count):
        start = time.perf_counter_ns()
        operation()
        results.append((time.perf_counter_ns() - start) / 1000)
    info = process.memory_full_info()
    print(json.dumps(dict(operation=label, median_us=statistics.median(results),
                          pss=info.pss, uss=info.uss)), flush=True)


def rings():
    row = quota_widget("codex-work", (1, [(300, 58, 1), (10080, 14, 2)]))
    assert len(row.get_children()) == 1
    row.destroy()


# No GTK event loop runs. The scheduled launch never starts a subprocess.
sample("quota", rings, 150)
term = Terminal(os.environ["HOME"], ["/bin/false"], 12, lambda _: None)
try:
    term.feed("encontrado ÀÉÍ\r\n".encode() + b"log row 1234567890\r\n" * 29990)

    def search():
        term.set_search("àéí")
        term.search_find_previous()
        assert term.selected_text() == "ÀÉÍ"

    sample("search", search, 15)
    term.select_all()

    def copy():
        assert term.selected_text().count("log row") == 29990

    sample("copy", copy, 15)
finally:
    term.stop()
    term.destroy()
