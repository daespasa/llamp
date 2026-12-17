#!/bin/bash
# Compare two installed or staged launcher paths on isolated Xwayland displays.
set -euo pipefail
baseline=$(realpath "$1")
candidate=$(realpath "$2")
out=$(realpath -m "$3")
mkdir -p "$out"
cd "$(dirname "$0")"
for i in 1 2 3; do
    order=(baseline candidate)
    if [[ $i == 2 ]]; then order=(candidate baseline); fi
    for name in "${order[@]}"; do
        echo "Round $i · $name"
        ./headless.sh python3 -u bench.py --stable "${!name}" --rounds 1 --logs --fill-all gtk > "$out/$name-$i.jsonl"
        test -s "$out/$name-$i.jsonl"
        tail -n 1 "$out/$name-$i.jsonl"
    done
done
