#!/bin/sh
# Builds the server of the samples, generates their applications, checks that they compile without a warning, and opens
# every page of them.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
docker build -q --target database -t bails-admin-database deploy/admin
container=$(docker run -d -e POSTGRES_PASSWORD=postgres -e DEMO_PASSWORD=demo -p 127.0.0.1::5432 bails-admin-database)
trap 'docker rm -fv "$container" > /dev/null' EXIT
tries=0
until docker exec "$container" pg_isready -q -h 127.0.0.1 -U postgres; do
	tries=$((tries + 1))
	if [ "$tries" = 300 ] || [ "$(docker inspect -f '{{.State.Running}}' "$container")" != true ]; then
		docker logs --tail 20 "$container" >&2
		exit 1
	fi
	sleep 1
done
server=$(docker port "$container" 5432/tcp | head -n 1)
deploy/admin/generate.sh "postgres://postgres:postgres@$server"
for sample in pagila adventureworks; do
	(
		cd "target/admin/$sample"
		export CARGO_TARGET_DIR="${ADMIN_TARGET_DIR:-$ROOT/target/crudifier-shop}"
		cargo clippy --all-targets -- -D warnings
		DATABASE_URL="postgres://demo:demo@$server/$sample" cargo test -- --nocapture
	)
done
docker exec "$container" env PGUSER=postgres reset.sh
