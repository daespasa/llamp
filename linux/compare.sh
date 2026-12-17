#!/bin/bash
# Keep each pair close together to reduce drift as shared libraries come and go.
set -euo pipefail
cd "$(dirname "$0")"
out=${1:-target/measurements}
mkdir -p "$out"
export LLAMP_MEASURE=1
for n in 1 2 3; do
  variants=(vte compact)
  if [[ $n == 2 ]]; then variants=(compact vte); fi
  for variant in "${variants[@]}"; do : > "$out/$variant-$n.log"; done
  for suite in smoke_unified smoke_files smoke smoke_commands smoke_preferences; do
    for variant in "${variants[@]}"; do
      echo "$n $suite $variant"
      log="$out/$variant-$n.log"
      if [[ $variant == compact ]]; then
        LLAMP_RENDERER=compact MALLOC_ARENA_MAX=2 MALLOC_TRIM_THRESHOLD_=131072 bash test.sh "$suite" >>"$log" 2>&1
      else
        LLAMP_RENDERER=vte bash test.sh "$suite" >>"$log" 2>&1
      fi
      if grep -E 'Traceback|CRITICAL|^ERROR|^FAIL' "$log"; then exit 1; fi
    done
  done
done
/usr/bin/python3 compare.py "$out" PSS
/usr/bin/python3 compare.py "$out" USS
