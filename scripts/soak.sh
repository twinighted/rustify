#!/usr/bin/env bash
# Soaks a running Rustify for leaks, stability and speed, for 10 hours by default.
#
#   scripts/soak.sh [hours] [pid] [log]
#
# With no pid it looks for a process called Rustify. Every minute it writes the
# resident memory (RSS), CPU time and thread count to the log and to a summary at
# the end. It fails if the process dies, if RSS grows by more than 80 MiB after the
# first ten minutes, or if it used more than 2 % CPU on average.
#
# Run the power lab report next to it for wake counts and CPU ticks:
#   cargo test --locked -p rustify --features lab --bin Rustify idle_power_report -- --nocapture
set -u

hours=${1:-10}
pid=${2:-$(pgrep -n -x Rustify 2>/dev/null || pgrep -n -f '/Rustify$' 2>/dev/null || true)}
log=${3:-soak-$(date +%Y%m%d-%H%M%S).log}
seconds=$((hours * 3600))
step=60

if [ -z "$pid" ] || [ ! -d "/proc/$pid" ]; then
    echo "soak: no running Rustify process found; start the app first or pass its pid" >&2
    exit 2
fi

rss_kb() { awk '/^VmRSS:/ { print $2 }' "/proc/$pid/status" 2>/dev/null; }
cpu_ticks() {
    awk '{ sub(/^.*\) /, ""); print $12 + $13 }' "/proc/$pid/stat" 2>/dev/null
}
threads() { awk '/^Threads:/ { print $2 }' "/proc/$pid/status" 2>/dev/null; }

start_ticks=$(cpu_ticks)
start_rss=$(rss_kb)
first=$(date +%s)
base_rss=""
fail=0

echo "# soak pid=$pid hours=$hours start=$(date -Iseconds) start_rss_kb=${start_rss:-?}" | tee "$log"
printf '%-8s %10s %12s %8s\n' elapsed rss_kb cpu_ticks threads | tee -a "$log"

elapsed=0
while [ "$elapsed" -lt "$seconds" ]; do
    sleep "$step" &
    wait $!
    elapsed=$(( $(date +%s) - first ))
    if [ ! -d "/proc/$pid" ]; then
        echo "FAIL: process $pid exited after ${elapsed}s" | tee -a "$log"
        fail=1
        break
    fi
    rss=$(rss_kb); ticks=$(cpu_ticks); thr=$(threads)
    printf '%-8s %10s %12s %8s\n' "${elapsed}s" "${rss:-?}" "${ticks:-?}" "${thr:-?}" | tee -a "$log"
    if [ "$elapsed" -ge 600 ] && [ -z "$base_rss" ]; then
        base_rss=$rss
    fi
    if [ -n "$base_rss" ] && [ -n "$rss" ] && [ $((rss - base_rss)) -gt 81920 ]; then
        echo "FAIL: RSS grew by $(( (rss - base_rss) / 1024 )) MiB since 10 minutes" | tee -a "$log"
        fail=1
        break
    fi
done

end_ticks=$(cpu_ticks)
wall=$(( $(date +%s) - first ))
if [ -n "$start_ticks" ] && [ -n "$end_ticks" ] && [ "$wall" -gt 0 ]; then
    # CPU percent of one core: clock ticks (usually 100 per second) over wall seconds.
    cpu=$(awk -v d="$((end_ticks - start_ticks))" -v w="$wall" 'BEGIN { printf "%.2f", d / 100.0 / w * 100.0 }')
    echo "CPU average: ${cpu}% of one core over ${wall}s" | tee -a "$log"
    awk -v c="$cpu" 'BEGIN { exit !(c > 2.0) }' && { echo "FAIL: average CPU above 2%" | tee -a "$log"; fail=1; }
fi
end_rss=$(rss_kb)
echo "RSS: start ${start_rss:-?} kB, end ${end_rss:-?} kB, log $log" | tee -a "$log"
exit "$fail"
