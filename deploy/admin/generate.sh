#!/bin/sh
# Writes the admin application of each sample into target/admin/<sample>, from the server at the URL given, such as
# postgres://postgres:secret@127.0.0.1:5432, with the test that opens every page. CARGO_BAILS names the generator's
# binary; without it, Cargo builds and runs it.
set -eu

URL=${1:?usage: deploy/admin/generate.sh postgres://user:password@host:port}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
for sample in pagila adventureworks; do
	# AdventureWorks has its tables a second time, as views of short names, in schemas of their own.
	schemas=public
	[ "$sample" = pagila ] || schemas="humanresources person production purchasing sales"
	project=target/admin/$sample
	rm -rf "target/admin/${sample:?}"
	set --
	for schema in $schemas; do
		set -- "$@" --schema "$schema"
	done
	${CARGO_BAILS:-cargo run -q --locked -p bails-crudifier --} bails admin --from "$URL/$sample" --out "$project" --name "$sample" \
		--bails-path ../../.. "$@"
	mkdir -p "$project/tests"
	sed "s/sample_admin/$sample/" deploy/admin/every_page.rs > "$project/tests/every_page.rs"
done
