#!/usr/bin/env bash
# probe.sh <command…>: starts an installed window and waits until the daemon that came with it answers,
# also once the window is gone.
set -euo pipefail
crucible="target/release/crucible"
"$@" &
window=$!
for _ in $(seq 60); do
    if "$crucible" status; then
        kill "$window" 2>/dev/null || true
        wait "$window" 2>/dev/null || true
        "$crucible" status
        "$crucible" stop
        exit 0
    fi
    sleep 1
done
echo "the daemon did not start"
cat "$CRUCIBLE_DATA"/*.log 2>/dev/null || true
kill "$window" 2>/dev/null || true
exit 1
