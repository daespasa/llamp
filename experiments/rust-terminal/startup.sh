#!/bin/bash
# Run under headless.sh with the stable, previous and current launchers.
set -euo pipefail
stable=$1
previous=$2
current=$3
for order in 'stable previous current' 'previous current stable' 'current stable previous' \
             'current previous stable' 'previous stable current' 'stable current previous'; do
    for name in $order; do
        echo "$name"
        python3 -u bench.py --stable "${!name}" --rounds 1 --startup gtk
    done
done
