#!/usr/bin/env bash
# probe.sh <command…>: starts an installed window and waits until the daemon that came with it answers,
# also once the window is gone.
set -euo pipefail
crucible="target/release/crucible"
"$@" &
window=$!
end() {
    if [ -r "/proc/$window/winpid" ]; then
        # On Windows kill ends what the window has started as well, and with it the daemon.
        taskkill //F //PID "$(cat "/proc/$window/winpid")" >/dev/null 2>&1 || true
    else
        kill "$window" 2>/dev/null || true
    fi
}
for _ in $(seq 60); do
    if "$crucible" status; then
        end
        wait "$window" 2>/dev/null || true
        "$crucible" status
        "$crucible" stop
        exit 0
    fi
    sleep 1
done
echo "the daemon did not start"
cat "$CRUCIBLE_DATA"/*.log 2>/dev/null || true
end
exit 1
