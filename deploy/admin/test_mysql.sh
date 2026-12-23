#!/bin/sh
# Generates the application of Sakila, the film rental of MySQL's own, from a server of MySQL and then of MariaDB, checks
# that it compiles without a warning, and opens every page of it (#1253).
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
# Sakila (BSD License), as jOOQ keeps it.
SAKILA=https://raw.githubusercontent.com/jOOQ/sakila/e089a5b1ec9af0df7a9c6a5d47d49fa1736a4e84/mysql-sakila-db
data=$(mktemp -d)
container=
trap 'rm -rf "$data"; [ -z "$container" ] || docker rm -fv "$container" > /dev/null' EXIT
curl -fsSL --retry 3 -o "$data/schema.sql" "$SAKILA/mysql-sakila-schema.sql"
curl -fsSL --retry 3 -o "$data/data.sql" "$SAKILA/mysql-sakila-insert-data.sql"
(cd "$data" && sha256sum -c --quiet) <<'SUMS'
f2c41c3bf6d6c239941b4f98fb37afad21f6be12b82bf586202529a793ccc2ee  schema.sql
353ef858e4d2d1a60549969283434da15b905aef3ca7099d82b649b75f8de99f  data.sql
SUMS

for image in ${1:-mysql:8.4 mariadb:11.4}; do
	client=${image%:*}
	container=$(docker run -d -e MYSQL_ROOT_PASSWORD=root -p 127.0.0.1::3306 "$image")
	tries=0
	# The server of the first start, which ends once it is set up, answers on its socket alone.
	until docker exec -e MYSQL_PWD=root "$container" "$client" -h 127.0.0.1 -u root -e 'select 1' > /dev/null 2>&1; do
		tries=$((tries + 1))
		if [ "$tries" = 120 ] || [ "$(docker inspect -f '{{.State.Running}}' "$container")" != true ]; then
			docker logs --tail 20 "$container" >&2
			exit 1
		fi
		sleep 1
	done
	{
		cat "$data/schema.sql"
		# In one transaction, which takes seconds instead of minutes.
		echo 'use sakila; set autocommit = 0;'
		cat "$data/data.sql"
		echo 'commit; analyze table film, actor, customer, rental, payment;'
	} | docker exec -i -e MYSQL_PWD=root "$container" "$client" -h 127.0.0.1 -u root > /dev/null
	url=mysql://root:root@$(docker port "$container" 3306/tcp | head -n 1)/sakila
	rm -rf target/admin/sakila
	${CARGO_BAILS:-cargo run -q --locked -p bails-crudifier --} bails admin --from "$url" --out target/admin/sakila \
		--name sakila --bails-path ../../.. --mcp
	mkdir -p target/admin/sakila/tests
	sed "s/sample_admin/sakila/" deploy/admin/every_page.rs > target/admin/sakila/tests/every_page.rs
	(
		cd target/admin/sakila
		export CARGO_TARGET_DIR="${ADMIN_TARGET_DIR:-$ROOT/target/crudifier-shop}"
		cargo clippy --workspace --all-targets -- -D warnings
		DATABASE_URL=$url cargo test -- --nocapture
	)
	docker rm -fv "$container" > /dev/null
	container=
done
