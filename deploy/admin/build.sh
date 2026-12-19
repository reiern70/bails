#!/bin/sh
# Builds the images of the admin demos: bails-admin-database, bails-admin-pagila and bails-admin-adventureworks, the
# applications generated anew from the first.
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
docker build --target database -t bails-admin-database deploy/admin
container=$(docker run -d -e POSTGRES_PASSWORD=postgres -e DEMO_PASSWORD=demo -p 127.0.0.1::5432 bails-admin-database)
trap 'docker rm -fv "$container" > /dev/null' EXIT
until docker exec "$container" pg_isready -q -h 127.0.0.1 -U postgres; do
	[ "$(docker inspect -f '{{.State.Running}}' "$container")" = true ] || { docker logs --tail 20 "$container" >&2; exit 1; }
	sleep 1
done
deploy/admin/generate.sh "postgres://postgres:postgres@$(docker port "$container" 5432/tcp | head -n 1)"
for sample in pagila adventureworks; do
	docker build --target admin --build-arg CARGO_BUILD_JOBS --build-context "bails=$ROOT" --build-context "project=target/admin/$sample" \
		-t "bails-admin-$sample" deploy/admin
done
