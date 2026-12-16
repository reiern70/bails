#!/usr/bin/env bash
# Runs the benchmarks of #38: the big page in Bails and in Wicket, on this machine, and writes what it measured into
# bench/results/<date>/, one JSON file per run, and its summary, summary.md, which docs/benchmarks.md quotes.
#
#   bench/run.sh [build] [check] [pages] [startup] [latency] [scaling] [memory] [alloc] [profile] [charts]
#   bench/run.sh [regress] [baseline]
#
# (all of the first line by default). `regress`, before a release, measures the flows of Bails' big page with one user
# and the click on a row of a 25-row page with 16 users on 8 cores, and fails when one is worse than in BASELINE
# (bench/baseline.json, the last release's) by more than TOLERANCE (0.25); `baseline` writes their numbers there
# (#844). Both build the Bails side they need, so they need neither Java nor Maven.
#
# `check` has the driver follow each scenario once on both servers, and stops the script, with why, when a page no
# longer answers as the driver expects; it runs before the first step that drives the pages (latency, scaling, memory,
# alloc, profile) even when it is not named (#348).
#
# Before each measured run the script samples for 3 seconds how busy each CPU is, while the servers are idle, and waits
# until the rest of the machine keeps fewer than MAX_LOAD CPUs busy. It then pins the server to the 4 least busy
# physical cores and the driver to the 4 next, one thread of each, the sibling threads left free (bench/cpus.py), unless
# SERVER_CPUS and DRIVER_CPUS fix them. Each run writes its CPUs, the CPUs the rest of the machine used before and
# during it, and the 1-minute load before and after it. The settings below can be changed from the environment.
#
# Needs: Rust (cargo), Java 21 (JAVA_HOME) and Maven; for the flame graphs, async-profiler (ASYNC_PROFILER, the
# directory of its release) and flamegraph.pl (FLAMEGRAPH), from https://github.com/brendangregg/FlameGraph.
set -euo pipefail

BENCH=$(cd "$(dirname "$0")" && pwd)
FIXED_SERVER_CPUS=${SERVER_CPUS:-}
FIXED_DRIVER_CPUS=${DRIVER_CPUS:-}
SERVER_CPUS=${SERVER_CPUS:-8,10,12,14}
DRIVER_CPUS=${DRIVER_CPUS:-0,2,4,6}
OTHER_BUSY=
HEAP=${HEAP:-4g}
MAX_LOAD=${MAX_LOAD:-6}
RUNS=${RUNS:-3}
WARMUP=${WARMUP:-10}
SECS=${SECS:-20}
USERS=${USERS:-1 4}
SCALING_USERS=${SCALING_USERS:-1 4 16 64}
SCENARIOS=${SCENARIOS:-new row list get}
BAILS_STORES=${BAILS_STORES:-memory sealed}
ASYNC_PROFILER=${ASYNC_PROFILER:-$HOME/bench-tools/async-profiler-4.6-linux-x64}
FLAMEGRAPH=${FLAMEGRAPH:-$HOME/bench-tools/flamegraph.pl}
OUT=${OUT:-$BENCH/results/$(date +%Y-%m-%d)}
BASELINE=${BASELINE:-$BENCH/baseline.json}
# What `regress` compares a baseline's machine with: a baseline of another machine does not compare.
MACHINE="$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs), $(nproc) CPUs"
# What `cool` asks bench/cpus.py for besides its 3 seconds: the cores of the server and of the driver.
COOL_ARGS=
# The builds go under the repository's target/, which git ignores.
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$BENCH/../target/bench}
WICKET_TARGET=$BENCH/../target/bench-wicket
JAVA=${JAVA_HOME:+$JAVA_HOME/bin/}java

# BENCH_PORT moves the Bails server off 8081, and Wicket's to the port after it, so runs of different checkouts can be
# made side by side; BENCH_WICKET_PORT moves Wicket's alone.
BAILS_PORT=${BENCH_PORT:-8081}
WICKET_PORT=${BENCH_WICKET_PORT:-$((BAILS_PORT + 1))}
driver() { BENCH_CPUS="$SERVER_CPUS $DRIVER_CPUS" BENCH_OTHER_BUSY=$OTHER_BUSY \
    BENCH_BAILS_URL=http://127.0.0.1:$BAILS_PORT BENCH_WICKET_URL=http://127.0.0.1:$WICKET_PORT \
    taskset -c "$DRIVER_CPUS" "$CARGO_TARGET_DIR/release/bench-driver" "$@"; }
STEPS=${*:-build check pages startup latency scaling memory alloc profile charts}
SERVER_PID=
WORK=$(mktemp -d)

mkdir -p "$OUT"
trap 'stop; rm -rf "$WORK"' EXIT

log() { echo "$(date +%T) $*" >&2; }

# Waits until the rest of the machine keeps fewer than MAX_LOAD CPUs busy, then picks the least busy cores for the
# server and the driver, and moves the server there.
cool() {
    while :; do
        local picked
        # shellcheck disable=SC2086
        read -r -a picked < <(python3 "$BENCH/cpus.py" 3 $COOL_ARGS)
        OTHER_BUSY=${picked[2]}
        if awk -v b="$OTHER_BUSY" -v m="$MAX_LOAD" 'BEGIN { exit !(b < m) }'; then
            SERVER_CPUS=${FIXED_SERVER_CPUS:-${picked[0]}}
            DRIVER_CPUS=${FIXED_DRIVER_CPUS:-${picked[1]}}
            if [[ -n $SERVER_PID ]]; then
                taskset -a -p -c "$SERVER_CPUS" "$SERVER_PID" >/dev/null
            fi
            return
        fi
        log "$OTHER_BUSY CPUs busy, 1-minute load $(cut -d' ' -f1 /proc/loadavg): waiting until fewer than $MAX_LOAD are"
        sleep 30
    done
}

now_ns() { date +%s%N; }

# Starts the Bails application with the state store $1, and the features $2, and waits for its first answer.
start_bails() {
    local since
    since=$(now_ns)
    BENCH_ADDR=127.0.0.1:$BAILS_PORT BENCH_STORE=$1 BENCH_FILE_DIR=$WORK/bails-files \
        taskset -c "$SERVER_CPUS" "$CARGO_TARGET_DIR/release/bench-bails${2:-}" >"$WORK/server.log" 2>&1 &
    SERVER_PID=$!
    driver ready bails --since-ns "$since" --pid "$SERVER_PID"
}

# Starts the Wicket application, with the JVM options $1 (a profiler's agent), and waits for its first answer.
start_wicket() {
    local since
    since=$(now_ns)
    rm -rf "$WORK/wicket-tmp" && mkdir -p "$WORK/wicket-tmp"
    # shellcheck disable=SC2086
    taskset -c "$SERVER_CPUS" "$JAVA" -Xms"$HEAP" -Xmx"$HEAP" ${1:-} -Dport=$WICKET_PORT \
        -Djava.io.tmpdir="$WORK/wicket-tmp" -cp "$WICKET_TARGET/classes:$WICKET_TARGET/lib/*" bench.Main \
        >"$WORK/server.log" 2>&1 &
    SERVER_PID=$!
    driver ready wicket --since-ns "$since" --pid "$SERVER_PID"
}

stop() {
    if [[ -n $SERVER_PID ]]; then
        kill "$SERVER_PID" 2>/dev/null || true
        wait "$SERVER_PID" 2>/dev/null || true
        SERVER_PID=
    fi
}

# Starts the server of $1 (bails-<store> or wicket).
start() {
    case $1 in
        bails-*) start_bails "${1#bails-}" ;;
        wicket) start_wicket ;;
    esac
}

# The servers the latency step measures: SERVERS, or Bails with each of BAILS_STORES, and Wicket.
servers() {
    if [[ -n ${SERVERS:-} ]]; then
        echo "$SERVERS"
        return
    fi
    for store in $BAILS_STORES; do echo "bails-$store"; done
    echo wicket
}

# One measured run: server $1, scenario $2, users $3, run $4, into $OUT/$5. A run during which the rest of the machine
# kept MAX_LOAD CPUs or more busy is done again, up to 3 times; the last one is kept, with what it records.
measure() {
    local target=${1%%-*} file="$OUT/$5/$1-$2-u$3-r$4.json" attempt
    for attempt in 1 2 3; do
        cool
        log "$1 $2, $3 users, run $4"
        driver run "$target" "$2" --users "$3" --warmup "$WARMUP" --secs "$SECS" --pid "$SERVER_PID" >"$file"
        python3 -c 'import json, sys; sys.exit(json.load(open(sys.argv[1]))["other_cpus"] >= float(sys.argv[2]))' \
            "$file" "$MAX_LOAD" && return
        log "the rest of the machine was busier than $MAX_LOAD CPUs during the run (attempt $attempt)"
    done
}

build() {
    log "building"
    (cd "$BENCH" && cargo build --release -p bench-driver && cargo build --release -p bench-bails &&
        cp "$CARGO_TARGET_DIR/release/bench-bails" "$CARGO_TARGET_DIR/release/bench-bails-plain" &&
        cargo build --release -p bench-bails --features profile &&
        cp "$CARGO_TARGET_DIR/release/bench-bails" "$CARGO_TARGET_DIR/release/bench-bails-profile" &&
        cargo build --release -p bench-bails --features alloc &&
        cp "$CARGO_TARGET_DIR/release/bench-bails" "$CARGO_TARGET_DIR/release/bench-bails-alloc" &&
        cp "$CARGO_TARGET_DIR/release/bench-bails-plain" "$CARGO_TARGET_DIR/release/bench-bails")
    (cd "$BENCH/wicket" && mvn -q -B package)
}

# Has the driver follow each scenario once on both servers: a page it can no longer follow stops the script here, with
# why, before anything is measured (#348).
check() {
    local server
    for target in bails wicket; do
        server=$target
        [[ $target == bails ]] && server=bails-memory
        start "$server" >/dev/null
        if ! driver check "$target" >"$WORK/check.json"; then
            stop
            log "the driver cannot follow the $target page, so nothing is measured: bench/driver/src/main.rs no longer" \
                "matches what the page writes or how its events go"
            exit 1
        fi
        stop
        log "checked $target: $(cat "$WORK/check.json")"
    done
}

# The page's HTML from both, without the session id in its URLs: the second GET of a session.
pages() {
    mkdir -p "$OUT/pages"
    start_bails memory >/dev/null
    curl -fsS -c "$WORK/cookies" -o /dev/null "http://127.0.0.1:$BAILS_PORT/big"
    curl -fsS -b "$WORK/cookies" -o "$OUT/pages/bails.html" "http://127.0.0.1:$BAILS_PORT/big"
    stop
    start_wicket >/dev/null
    curl -fsSL -c "$WORK/cookies" -o /dev/null "http://127.0.0.1:$WICKET_PORT/big"
    curl -fsSL -b "$WORK/cookies" -o "$OUT/pages/wicket.html" "http://127.0.0.1:$WICKET_PORT/big"
    stop
    python3 "$BENCH/pages.py" "$OUT/pages/bails.html" "$OUT/pages/wicket.html" >"$OUT/pages/pages.md"
}

# The time from the start of the process to the page's first answer, RUNS times each.
startup() {
    mkdir -p "$OUT/startup"
    for server in bails-memory wicket; do
        for run in $(seq "$RUNS"); do
            cool
            start "$server" >"$OUT/startup/$server-r$run.json"
            stop
        done
    done
}

# The four flows at USERS users each, RUNS runs each, each server started once.
latency() {
    mkdir -p "$OUT/latency"
    for server in $(servers); do
        cool
        start "$server" >/dev/null
        for scenario in $SCENARIOS; do
            for users in $USERS; do
                for run in $(seq "$RUNS"); do
                    measure "$server" "$scenario" "$users" "$run" latency
                done
            done
        done
        stop
    done
}

# Throughput and latency as the users grow, one run each.
scaling() {
    mkdir -p "$OUT/scaling"
    for server in bails-memory wicket; do
        cool
        start "$server" >/dev/null
        for scenario in new row; do
            for users in $SCALING_USERS; do
                measure "$server" "$scenario" "$users" 1 scaling
            done
        done
        stop
    done
}

# Resident memory at rest, and with 100 and 1,000 sessions each holding the page; for Wicket also the heap in use
# after a full collection.
memory() {
    mkdir -p "$OUT/memory"
    for server in bails-memory bails-sealed wicket; do
        cool
        start "$server" >"$OUT/memory/$server-rest.json"
        local opened=0
        for sessions in 100 1000; do
            # A server that runs out of memory is a result too: the file then says so.
            driver sessions "${server%%-*}" $((sessions - opened)) --pid "$SERVER_PID" \
                >"$OUT/memory/$server-$sessions.json" 2>"$OUT/memory/$server-$sessions.err" || true
            opened=$sessions
            if [[ $server == wicket ]]; then
                "${JAVA%java}jcmd" "$SERVER_PID" GC.run >/dev/null
                "${JAVA%java}jcmd" "$SERVER_PID" GC.heap_info >"$OUT/memory/$server-$sessions-heap.txt"
                grep VmRSS "/proc/$SERVER_PID/status" >>"$OUT/memory/$server-$sessions-heap.txt"
                du -sk "$WORK/wicket-tmp" >>"$OUT/memory/$server-$sessions-heap.txt"
            fi
        done
        stop
    done
}

# What each flow allocates: the bytes per request, counted by a global allocator in Bails (a binary of its own, as the
# counting costs) and by HotSpot's counter of the bytes its threads allocated in Wicket; where Wicket allocates
# (async-profiler's allocation profile); and what the pages Wicket keeps in the sessions are made of (the heap's class
# histogram with 100 sessions).
alloc() {
    mkdir -p "$OUT/alloc"
    for scenario in $SCENARIOS; do
        cool
        start_bails memory -alloc >/dev/null
        driver run bails "$scenario" --users 1 --warmup "$WARMUP" --secs "$SECS" --pid "$SERVER_PID" \
            >"$OUT/alloc/bails-$scenario.json"
        stop
    done
    cool
    start_wicket "-XX:+UnlockDiagnosticVMOptions -XX:+DebugNonSafepoints" >/dev/null
    for scenario in $SCENARIOS; do
        cool
        driver run wicket "$scenario" --users 1 --warmup "$WARMUP" --secs "$SECS" --pid "$SERVER_PID" \
            >"$OUT/alloc/wicket-$scenario.json"
    done
    for scenario in new row; do
        cool
        "$ASYNC_PROFILER/bin/asprof" start -e alloc "$SERVER_PID" >/dev/null
        driver run wicket "$scenario" --users 1 --warmup 0 --secs "$SECS" --pid "$SERVER_PID" >/dev/null
        "$ASYNC_PROFILER/bin/asprof" stop -o collapsed -f "$OUT/alloc/wicket-$scenario.folded" "$SERVER_PID"
        "$FLAMEGRAPH" --title "Wicket: $scenario, bytes allocated" --colors mem --countname bytes --width 1600 \
            "$OUT/alloc/wicket-$scenario.folded" >"$OUT/alloc/wicket-$scenario.svg"
    done
    driver sessions wicket 100 --pid "$SERVER_PID" >/dev/null
    "${JAVA%java}jcmd" "$SERVER_PID" GC.class_histogram | head -30 >"$OUT/alloc/wicket-histogram-100-sessions.txt"
    stop
}

# The charts of docs/benchmarks.md, from these results.
charts() {
    python3 "$BENCH/charts.py" "$OUT" "$OUT/charts"
}

# Flame graphs of the first GET, the Ajax click on a row and the Ajax click that updates the list, with 4 users.
profile() {
    mkdir -p "$OUT/profile"
    for scenario in new row list; do
        cool
        log "profiling bails $scenario"
        start_bails memory -profile >/dev/null
        driver run bails "$scenario" --users 4 --warmup "$WARMUP" --secs 2 >/dev/null
        curl -fsS -X POST "http://127.0.0.1:$BAILS_PORT/bench/profile/start" >/dev/null
        driver run bails "$scenario" --users 4 --warmup 0 --secs "$SECS" --pid "$SERVER_PID" \
            >"$OUT/profile/bails-$scenario.json"
        curl -fsS -X POST "http://127.0.0.1:$BAILS_PORT/bench/profile/stop?out=$OUT/profile/bails-$scenario.folded"
        stop
        "$FLAMEGRAPH" --title "Bails: $scenario" --width 1600 "$OUT/profile/bails-$scenario.folded" \
            >"$OUT/profile/bails-$scenario.svg"

        cool
        log "profiling wicket $scenario"
        # Without it the JVM reports frames at safepoints only, which async-profiler's documentation warns against.
        start_wicket "-XX:+UnlockDiagnosticVMOptions -XX:+DebugNonSafepoints" >/dev/null
        driver run wicket "$scenario" --users 4 --warmup "$WARMUP" --secs 2 >/dev/null
        "$ASYNC_PROFILER/bin/asprof" start -e itimer -i 1ms "$SERVER_PID" >/dev/null
        driver run wicket "$scenario" --users 4 --warmup 0 --secs "$SECS" --pid "$SERVER_PID" \
            >"$OUT/profile/wicket-$scenario.json"
        "$ASYNC_PROFILER/bin/asprof" stop -o collapsed -f "$OUT/profile/wicket-$scenario.folded" "$SERVER_PID"
        stop
        "$FLAMEGRAPH" --title "Wicket: $scenario" --width 1600 "$OUT/profile/wicket-$scenario.folded" \
            >"$OUT/profile/wicket-$scenario.svg"
    done
}

# The flows `regress` and `baseline` measure, RUNS runs each, into $OUT/regress (#844): those of the big page with one
# user, whose CPU per request a slower request shows, and the click on a row of a 25-row page with 16 users, the server
# on one thread of each of 8 cores and the driver on their siblings, whose throughput a contended lock shows (#821).
regress_runs() {
    rm -rf "$OUT/regress" && mkdir -p "$OUT/regress"
    log "building the Bails side"
    (cd "$BENCH" && cargo build --release -p bench-driver && cargo build --release -p bench-bails)
    cool
    start bails-memory >/dev/null
    if ! driver check bails >/dev/null; then
        stop
        log "the driver cannot follow the bails page, so nothing is measured"
        exit 1
    fi
    for scenario in new row list get; do
        for run in $(seq "$RUNS"); do
            measure bails-memory "$scenario" 1 "$run" regress
        done
    done
    stop
    COOL_ARGS="8 4 siblings"
    cool
    ROWS=25 start_bails memory >/dev/null
    for run in $(seq "$RUNS"); do
        measure bails-rows25 row 16 "$run" regress
    done
    stop
    COOL_ARGS=
}

# Before a release: fails when a flow is worse than in BASELINE by more than TOLERANCE (#844).
regress() {
    regress_runs
    python3 "$BENCH/regress.py" compare "$BASELINE" "$OUT/regress" "$MACHINE" | tee "$OUT/regress/regress.md"
}

# Writes the flows' numbers into BASELINE, to be committed with the change that made them (#844).
baseline() {
    regress_runs
    python3 "$BENCH/regress.py" write "$OUT/regress" "$BASELINE" "$MACHINE" "$(git -C "$BENCH" rev-parse --short HEAD)"
}

{
    echo "machine: $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs), $(nproc) CPUs, $(free -g | awk '/Mem:/ {print $2}') GB"
    echo "kernel: $(uname -r)"
    echo "rust: $(rustc --version)"
    echo "java: $("$JAVA" -version 2>&1 | head -1)"
    echo "server: 4 CPUs, driver: 4 CPUs, each run on the least busy cores then (bench/cpus.py), heap: $HEAP"
    echo "warm-up: $WARMUP s, runs of $SECS s, at most $MAX_LOAD CPUs busy elsewhere before each run"
    echo "bails: $(git -C "$BENCH" rev-parse --short HEAD)"
} >"$OUT/machine.txt"

checked=
for step in $STEPS; do
    case $step in
        check) checked=1 ;;
        latency | scaling | memory | alloc | profile) [[ -n $checked ]] || { checked=1 && check; } ;;
    esac
    $step
done
python3 "$BENCH/report.py" "$OUT" >"$OUT/summary.md"
log "done: $OUT/summary.md"
