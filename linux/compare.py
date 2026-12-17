"""Report all samples, including cases in which the baseline wins."""

from pathlib import Path
import statistics
import sys
import json


def read(path):
    points = {}
    for line in path.read_text().splitlines():
        if line.startswith(metric + " "):
            _, name, value = line.split()
            assert name not in points
            points[name] = int(value) / 2**20
    assert len(points) == 36, path
    return points


root = Path(sys.argv[1])
metric = sys.argv[2] if len(sys.argv) > 2 else "PSS"
assert metric in ("PSS", "USS")
print(metric)
samples = {
    v: [read(root / f"{v}-{i}.log") for i in range(1, 4)] for v in ("vte", "compact")
}
(root / f"{metric}-samples.json").write_text(json.dumps(samples, indent=2) + "\n")
print("| Flow | VTE MiB | Rust MiB | Paired difference MiB | Lower in |")
print("|---|---:|---:|---:|---:|")
for key in samples["vte"][0]:
    a, b = (statistics.median(s[key] for s in runs) for runs in samples.values())
    diffs = [c[key] - v[key] for v, c in zip(samples["vte"], samples["compact"])]
    delta = statistics.median(diffs)
    wins = sum(d < 0 for d in diffs)
    print(f"| {key} | {a:.2f} | {b:.2f} | {delta:+.2f} | {wins}/3 |")

# Compare within each pair as well as across the two independent medians.
# Keep noisy or tied results visible instead of rounding them into an improvement.
def verdict(key):
    a, b = ([s[key] for s in runs] for runs in samples.values())
    diff = statistics.median(y - x for x, y in zip(a, b))
    return statistics.median(b) < statistics.median(a) and diff < 0


review = [k for k in samples["vte"][0] if not verdict(k)]
print(f"Lower on both measures: {36 - len(review)}/36")
if review:
    print("Review:", ", ".join(review))
    if "--require-lower" in sys.argv:
        raise SystemExit(1)
