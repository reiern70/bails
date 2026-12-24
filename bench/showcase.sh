# The steps of bench/run.sh that measure the showcase's pages (#38): /customers, /customer/<id>, /button and /fifty, in
# Bails and in Wicket, on Jetty and on Spring Boot, with their customers in PostgreSQL. run.sh reads this file.
#
#   statements  how many statements each flow sends to the database
#   flows       each flow in a closed loop: throughput and the server's CPU time per request
#   rates       each flow under an open-model load of RATE requests a second, and the journey at each of JOURNEY_RATES
#   awake       flows at RATE with the server's cores kept from sleeping, which shows what their waking costs (#1655)
#   limits      the highest rate each server takes with its p99 under 50 ms
#   pauses      the collector's pauses (JFR) under an open-model load, and how they move p99
#   sessions    resident memory with 1,000 and 10,000 sessions of 3 pages each
#   images      the size of each application's container image, and the time from the start to the first answer
#   flames      flame graphs of the table's first GET and of the form
#
# A server is bails-<store> (bails-backed keeps its pages in memory and in files, as Wicket does), wicket, on Jetty, or wicket-spring; with -nodb after it, its customers are in memory.
# Wicket's collector is G1, or ZGC with -zgc after its name, and its heap HEAP, or 512 MB with -512m.
# PostgreSQL runs in Docker on the host's network, on DB_CPUS, and is seeded anew (schema.sql) for each server.

SHOWCASE_SERVERS=${SHOWCASE_SERVERS:-bails-memory bails-backed bails-sealed wicket wicket-spring bails-memory-nodb wicket-nodb}
# Those of the steps `rates` and `limits`.
RATE_SERVERS=${RATE_SERVERS:-bails-memory bails-backed bails-sealed wicket wicket-spring}
FLOWS=${FLOWS:-table page sort search edit save refused button fifty}
LIMIT_FLOWS=${LIMIT_FLOWS:-table page save button journey}
RATE=${RATE:-200}
JOURNEY_RATES=${JOURNEY_RATES:-100 250 500 1000 2000 4000}
OPEN_USERS=${OPEN_USERS:-256}
FLOW_USERS=${FLOW_USERS:-16}
POSTGRES_IMAGE=${POSTGRES_IMAGE:-postgres:17-alpine}
POSTGRES_PORT=${POSTGRES_PORT:-$((WICKET_PORT + 20))}
# The server on 4 cores, one thread of each, as everywhere; the database and the driver on 2 cores each, both threads.
SHOWCASE_SERVER_CPUS=${SHOWCASE_SERVER_CPUS:-8,10,12,14}
DB_CPUS=${DB_CPUS:-4,5,6,7}
SHOWCASE_DRIVER_CPUS=${SHOWCASE_DRIVER_CPUS:-0,1,2,3}
SPRING_TARGET=$BENCH/../target/bench-wicket-spring
DB=

psql_db() { docker exec -i "$DB" psql -h 127.0.0.1 -p "$POSTGRES_PORT" -U postgres -d bench -v ON_ERROR_STOP=1 -q -t -A "$@"; }

start_db() {
    [[ -z $DB ]] || return 0
    FIXED_SERVER_CPUS=$SHOWCASE_SERVER_CPUS FIXED_DRIVER_CPUS=$SHOWCASE_DRIVER_CPUS
    SERVER_CPUS=$FIXED_SERVER_CPUS DRIVER_CPUS=$FIXED_DRIVER_CPUS
    DB=$(docker run -d --network host --cpuset-cpus "$DB_CPUS" --shm-size 256m -e POSTGRES_PASSWORD=bench \
        -e POSTGRES_DB=bench "$POSTGRES_IMAGE" -c listen_addresses=127.0.0.1 -c port="$POSTGRES_PORT")
    # Its own start listens on a socket alone until the database is there.
    until psql_db -c 'SELECT 1' >/dev/null 2>&1; do sleep 0.3; done
}

stop_db() {
    [[ -z $DB ]] || docker rm -f -v "$DB" >/dev/null
    DB=
}

# Starts the server $1 with the JVM options $2, and prints the time to its first answer.
start_showcase() {
    local since name=${1%-nodb} jdbc=() options
    since=$(now_ns)
    # shellcheck disable=SC2206
    options=(${2:-})
    if [[ $1 != *-nodb ]]; then
        psql_db <"$BENCH/schema.sql" 2>/dev/null
        psql_db -c CHECKPOINT
        since=$(now_ns)
        export BENCH_DATABASE=postgres://postgres:bench@127.0.0.1:$POSTGRES_PORT/bench
        jdbc=("-Ddatabase=jdbc:postgresql://127.0.0.1:$POSTGRES_PORT/bench?user=postgres&password=bench")
    else
        unset BENCH_DATABASE
    fi
    case $name in
        bails-*)
            rm -rf "$WORK/bails-files"
            BENCH_ADDR=127.0.0.1:$BAILS_PORT BENCH_STORE=${name#bails-} BENCH_FILE_DIR=$WORK/bails-files taskset -c "$SERVER_CPUS" \
                "$CARGO_TARGET_DIR/release/bench-bails${3:-}" >"$WORK/server.log" 2>&1 &
            ;;
        wicket*)
            local target=$WICKET_TARGET main=bench.Main
            [[ $name != wicket-spring* ]] || { target=$SPRING_TARGET main=bench.spring.SpringMain; }
            local heap=$HEAP
            [[ $name != *-512m ]] || heap=512m
            [[ $name != *-zgc ]] || options+=(-XX:+UseZGC -XX:+ZGenerational)
            rm -rf "$WORK/wicket-tmp" && mkdir -p "$WORK/wicket-tmp"
            taskset -c "$SERVER_CPUS" "$JAVA" -Xms"$heap" -Xmx"$heap" "${options[@]}" "${jdbc[@]}" \
                -Dport="$WICKET_PORT" -Djava.io.tmpdir="$WORK/wicket-tmp" -cp "$target/classes:$target/lib/*" $main \
                >"$WORK/server.log" 2>&1 &
            ;;
    esac
    SERVER_PID=$!
    driver ready "${1%%-*}" --path /customers --since-ns "$since" --pid "$SERVER_PID"
}

# Has the server $1 follow the journey in a closed loop, for the JIT to compile what the flows share, and Bails the same.
warm_server() {
    driver run "${1%%-*}" journey --users "$FLOW_USERS" --warmup "${SERVER_WARMUP:-30}" --secs 1 >/dev/null
}

# An open-model run: server $1, scenario $2, rate $3, run $4, into $OUT/$5; the rest goes to the driver.
measure_open() {
    local file="$OUT/$5/$1-$2-q$3-r$4.json" attempt
    for attempt in 1 2 3; do
        cool
        log "$1 $2 at $3/s, run $4"
        driver open "${1%%-*}" "$2" --rate "$3" --users "$OPEN_USERS" --warmup "$WARMUP" --secs "$SECS" \
            --pid "$SERVER_PID" "${@:6}" >"$file"
        python3 -c 'import json, sys; sys.exit(json.load(open(sys.argv[1]))["other_cpus"] >= float(sys.argv[2]))' \
            "$file" "$MAX_LOAD" && return
        log "the rest of the machine was busier than $MAX_LOAD CPUs during the run (attempt $attempt)"
    done
}

# The statements PostgreSQL ran for 100 runs of each flow, from its log, over 100: transactions' own among them.
statements() {
    start_db
    mkdir -p "$OUT/statements"
    local server flow since before
    psql_db -c "ALTER SYSTEM SET log_statement = 'all'" -c 'SELECT pg_reload_conf()' >/dev/null
    for server in bails-memory wicket wicket-spring; do
        start_showcase "$server" >/dev/null
        for flow in $FLOWS; do
            # Once for the page the flow starts from, and one time of the flow more: the difference is the flow's.
            for since in 1 101; do
                before=$(docker logs "$DB" 2>&1 | grep -cE 'LOG:  (execute|statement)' || true)
                driver times "${server%%-*}" "$flow" "$since" >/dev/null
                sleep 0.3
                echo $(($(docker logs "$DB" 2>&1 | grep -cE 'LOG:  (execute|statement)') - before))
            done | awk -v s="$server" -v f="$flow" '{ n[NR] = $1 } END { print s, f, (n[2] - n[1]) / 100 }'
        done
        stop
    done >"$OUT/statements/statements.txt"
    psql_db -c 'ALTER SYSTEM RESET log_statement' -c 'SELECT pg_reload_conf()' >/dev/null
}

flows() {
    start_db
    mkdir -p "$OUT/flows"
    local server flow run
    for server in $SHOWCASE_SERVERS; do
        start_showcase "$server" >/dev/null
        warm_server "$server"
        for flow in $FLOWS; do
            for run in $(seq "$RUNS"); do
                measure "$server" "$flow" "$FLOW_USERS" "$run" flows
            done
        done
        stop
    done
}

rates() {
    start_db
    mkdir -p "$OUT/rates"
    local server flow run rate
    for server in $RATE_SERVERS; do
        start_showcase "$server" >/dev/null
        warm_server "$server"
        for run in $(seq "$RUNS"); do
            for flow in $FLOWS; do
                measure_open "$server" "$flow" "$RATE" "$run" rates
            done
            for rate in $JOURNEY_RATES; do
                measure_open "$server" journey "$rate" "$run" rates
            done
        done
        stop
    done
}

# AWAKE_FLOWS at RATE while a loop of the idle scheduling class, which gives way to the server, keeps each of its cores
# awake and at speed: at a low rate a request mostly wakes a core, and a JVM's own threads do that for it (#1655).
awake() {
    start_db
    mkdir -p "$OUT/awake"
    local server flow run cpu loops=()
    for server in $RATE_SERVERS; do
        start_showcase "$server" >/dev/null
        warm_server "$server"
        for cpu in ${SERVER_CPUS//,/ }; do
            chrt -i 0 taskset -c "$cpu" sh -c "while kill -0 $$ 2>/dev/null; do i=0; while [ \$i -lt 100000 ]; do i=\$((i + 1)); done; done" &
            loops+=($!)
        done
        for run in $(seq "$RUNS"); do
            for flow in ${AWAKE_FLOWS:-button}; do
                measure_open "$server" "$flow" "$RATE" "$run" awake
            done
        done
        kill "${loops[@]}"
        wait "${loops[@]}" 2>/dev/null || true
        loops=()
        stop
    done
}

limits() {
    start_db
    mkdir -p "$OUT/limits"
    local server flow run
    for server in $RATE_SERVERS; do
        for run in $(seq "$RUNS"); do
            # A JVM of its own for each run, as what one compiled stays with it.
            start_showcase "$server" >/dev/null
            warm_server "$server"
            for flow in $LIMIT_FLOWS; do
                cool
                log "the limit of $server $flow, run $run"
                driver limit "${server%%-*}" "$flow" --users "$OPEN_USERS" --warmup "$WARMUP" --secs "${LIMIT_SECS:-8}" \
                    --pid "$SERVER_PID" >"$OUT/limits/$server-$flow-r$run.json"
            done
            stop
        done
    done
}

# PAUSES: each a server, a scenario and a rate.
PAUSES=${PAUSES:-bails-memory/journey/1000 wicket/journey/1000 wicket-512m/journey/1000 wicket-zgc/journey/1000
    wicket-spring/journey/1000 bails-memory-nodb/new/50 wicket-nodb/new/50 wicket-zgc-nodb/new/50}
PAUSE_SECS=${PAUSE_SECS:-45}
# The recording starts with the JVM: started later, it has the JVM compile its code again, and the run after it measures
# that.
JFR=-XX:StartFlightRecording:name=gc,settings=none,dumponexit=false
JFR+=,+jdk.GCPhasePause#enabled=true,+jdk.GCPhasePause#threshold=0ms
JFR+=,+jdk.GarbageCollection#enabled=true,+jdk.GarbageCollection#threshold=0ms
pauses() {
    start_db
    mkdir -p "$OUT/pauses"
    local entry server scenario rate run name jcmd=${JAVA%java}jcmd
    for entry in $PAUSES; do
        IFS=/ read -r server scenario rate <<<"$entry"
        start_showcase "$server" "$JFR" >/dev/null
        warm_server "$server"
        for run in $(seq "$RUNS"); do
            name=$server-$scenario-q$rate-r$run
            SECS=$PAUSE_SECS measure_open "$server" "$scenario" "$rate" "$run" pauses --trace "$WORK/trace.txt"
            if [[ $server == wicket* ]]; then
                "$jcmd" "$SERVER_PID" JFR.dump name=gc filename="$WORK/gc.jfr" >/dev/null
                "${JAVA%java}jfr" print --json --events jdk.GCPhasePause,jdk.GarbageCollection "$WORK/gc.jfr" \
                    >"$WORK/gc.json"
                python3 "$BENCH/gc.py" "$WORK/gc.json" "$WORK/trace.txt" >"$OUT/pauses/$name.gc"
            fi
        done
        stop
    done
}

sessions() {
    start_db
    mkdir -p "$OUT/sessions"
    local server count opened pages
    for server in ${SESSION_SERVERS:-bails-memory bails-backed bails-sealed wicket wicket-512m wicket-spring}; do
        cool
        # The memory store needs room for them all; with files behind it, its default holds the pages used last.
        pages=100000
        [[ $server != bails-backed ]] || pages=10000
        BENCH_PAGES=$pages start_showcase "$server" >"$OUT/sessions/$server-rest.json"
        opened=0
        for count in 1000 10000; do
            log "$server, $count sessions of 3 pages"
            driver sessions "${server%%-*}" $((count - opened)) --pages 3 --pid "$SERVER_PID" \
                >"$OUT/sessions/$server-$count.json"
            opened=$count
            if [[ $server == bails-backed ]]; then
                sleep 5 # What waits for the disk is written.
                {
                    du -sk --apparent-size "$WORK/bails-files"
                    du -sk "$WORK/bails-files"
                    find "$WORK/bails-files" -type f | wc -l
                } >"$OUT/sessions/$server-$count-files.txt"
            fi
            if [[ $server == wicket* ]]; then
                {
                    "${JAVA%java}jcmd" "$SERVER_PID" GC.run >/dev/null
                    "${JAVA%java}jcmd" "$SERVER_PID" GC.heap_info
                    grep VmRSS "/proc/$SERVER_PID/status"
                    du -sk "$WORK/wicket-tmp"
                } >"$OUT/sessions/$server-$count-heap.txt"
            fi
        done
        stop
    done
}

# The images (bench/images), each on the smallest base of its kind, and the starts: of the process, as the other
# steps start it, with PostgreSQL.
images() {
    start_db
    mkdir -p "$OUT/images"
    local server run context container
    for server in bails-memory wicket wicket-spring; do
        for run in $(seq "$RUNS"); do
            cool
            start_showcase "$server" >"$OUT/images/$server-start-r$run.json"
            stop
        done
    done
    log "building the images"
    docker build -q -t bench38-bails -f "$BENCH/images/bails.Dockerfile" "$BENCH/.." >/dev/null
    context=$WORK/image
    for server in wicket wicket-spring; do
        local target=$WICKET_TARGET main=bench.Main
        [[ $server == wicket ]] || { target=$SPRING_TARGET main=bench.spring.SpringMain; }
        rm -rf "$context" && mkdir -p "$context" && cp -r "$target/classes" "$target/lib" "$context"
        # Tomcat is there for the step `cluster` alone.
        [[ $server != wicket ]] || rm -f "$context"/lib/tomcat-*
        docker build -q -t "bench38-$server" --build-arg MAIN="$main" -f "$BENCH/images/wicket.Dockerfile" "$context" \
            >/dev/null
    done
    for server in bails wicket wicket-spring; do
        # What a registry sends, compressed, and what the disk holds.
        container=$(docker create "bench38-$server")
        echo "$server $(docker save "bench38-$server" | gzip -6 | wc -c) $(docker export "$container" | wc -c)"
        docker rm "$container" >/dev/null
    done >"$OUT/images/sizes.txt"
    docker rmi bench38-bails bench38-wicket bench38-wicket-spring >/dev/null
}

flames() {
    start_db
    mkdir -p "$OUT/flames"
    local flow
    for flow in ${FLAME_FLOWS:-table save}; do
        cool
        log "profiling $flow"
        start_showcase bails-memory "" -profile >/dev/null
        warm_server bails
        driver run bails "$flow" --users 4 --warmup 20 --secs 2 >/dev/null
        curl -fsS -X POST "http://127.0.0.1:$BAILS_PORT/bench/profile/start" >/dev/null
        driver run bails "$flow" --users 4 --warmup 0 --secs "$SECS" >/dev/null
        curl -fsS -X POST "http://127.0.0.1:$BAILS_PORT/bench/profile/stop?out=$WORK/bails-$flow.folded"
        stop
        start_showcase wicket "-XX:+UnlockDiagnosticVMOptions -XX:+DebugNonSafepoints" >/dev/null
        warm_server wicket
        driver run wicket "$flow" --users 4 --warmup 20 --secs 2 >/dev/null
        "$ASYNC_PROFILER/bin/asprof" start -e itimer -i 1ms "$SERVER_PID" >/dev/null
        driver run wicket "$flow" --users 4 --warmup 0 --secs "$SECS" >/dev/null
        "$ASYNC_PROFILER/bin/asprof" stop -o collapsed -f "$WORK/wicket-$flow.folded" "$SERVER_PID"
        stop
        [[ -z ${KEEP_FOLDED:-} ]] || cp "$WORK"/*.folded "$OUT/flames"
        for server in bails wicket; do
            "$FLAMEGRAPH" --title "$server: $flow" --width 1600 --minwidth 0.5 "$WORK/$server-$flow.folded" \
                >"$OUT/flames/$server-$flow.svg"
        done
    done
}
