#!/bin/sh
# Times what a user does with a generated list of many rows (#1768): fills a PostgreSQL in Docker with ROWS orders
# (schema.sql), generates the admin application of its tables, runs lists.rs in it, in a release build, and prints the
# median of each step and of its queries. Everything it writes is in target/lists; the container goes at the end, and
# KEEP=1 keeps it for the next run, which then neither fills nor generates.
#
#   bench/lists/run.sh                        10 million rows, 3 runs of each step: some ten minutes with the builds
#   ROWS=100000 RUNS=1 bench/lists/run.sh     a trial
#   ONLY=search bench/lists/run.sh            only the steps whose name holds a text
#   LEAST=1 bench/lists/run.sh                every query of at least so many milliseconds, 20 by default
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
ROWS=${ROWS:-10000000}
PORT=${PORT:-55468}
NAME=bails-lists
OUT=target/lists
URL=postgres://postgres:secret@127.0.0.1:$PORT/postgres
mkdir -p "$OUT"

[ -n "${KEEP:-}" ] || trap 'docker rm -f -v "$NAME" >/dev/null' EXIT
if [ -z "$(docker ps -q -f "name=^$NAME\$")" ]; then
	# The settings of a small server; every statement goes into the log with its time.
	docker run -d --name "$NAME" -e POSTGRES_PASSWORD=secret -p "127.0.0.1:$PORT:5432" --shm-size=1g \
		postgres:17-alpine -c shared_buffers=2GB -c max_wal_size=8GB -c log_min_duration_statement=0 >/dev/null
	# Over TCP: while the image sets itself up, its server listens on its socket alone.
	until docker exec "$NAME" pg_isready -q -h 127.0.0.1 -U postgres; do sleep 1; done
	docker exec -i "$NAME" psql -q -U postgres -v rows="$ROWS" <bench/lists/schema.sql
	rm -rf "${OUT:?}/orders"
	cargo run -q --locked -p bails-crudifier -- bails admin --from "$URL" --out "$OUT/orders" --name orders \
		--bails-path ../../..
fi
mkdir -p "$OUT/orders/tests"
cp bench/lists/lists.rs "$OUT/orders/tests/lists.rs"
export CARGO_TARGET_DIR="$ROOT/$OUT/target" DATABASE_URL="$URL" LISTS_RUNS="${RUNS:-3}" LISTS_ONLY="${ONLY:-}"
cd "$OUT/orders"
cargo test -q --release --test lists --no-run
uptime
since=$(date -u +%Y-%m-%dT%H:%M:%SZ)
cargo test -q --release --test lists -- --nocapture >../times.txt || { tail -5 ../times.txt; exit 1; }
docker logs --since "$since" "$NAME" >../postgres.log 2>&1
python3 "$ROOT/bench/lists/report.py" ../times.txt ../postgres.log "${LEAST:-20}" | tee ../report.txt
