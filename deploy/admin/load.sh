#!/bin/sh
# Loads each sample into its seed, <sample>_seed, which reset.sh copies; PostgreSQL's image runs it at its first start.
# The role `demo`, the applications', reads and writes the rows and creates the audit log and the table of the
# saved views, and owns nothing else.
set -eu

run() {
	psql -q -v ON_ERROR_STOP=1 -U postgres -o /dev/null "$@"
}

run -v password="${DEMO_PASSWORD:?the password of the role demo}" <<'SQL'
create role demo login password :'password';
SQL
for sample in pagila adventureworks; do
	run -c "create database ${sample}_seed"
done
run -d pagila_seed -f /samples/pagila/pagila-schema.sql
run -d pagila_seed -f /samples/pagila/pagila-data.sql
# The sample's own script reads its files from the folder it runs in.
(cd /samples/adventureworks && run -d adventureworks_seed -f install.sql)
for sample in pagila adventureworks; do
	run -d "${sample}_seed" <<'SQL'
select format('refresh materialized view %I.%I', schemaname, matviewname) from pg_matviews where not ispopulated \gexec
select format('grant usage, create on schema %I to demo', nspname) from pg_namespace
	where nspname !~ '^pg_' and nspname <> 'information_schema' \gexec
select format('grant select, insert, update, delete on all tables in schema %I to demo', nspname) from pg_namespace
	where nspname !~ '^pg_' and nspname <> 'information_schema' \gexec
select format('grant usage on all sequences in schema %I to demo', nspname) from pg_namespace
	where nspname !~ '^pg_' and nspname <> 'information_schema' \gexec
vacuum analyze;
SQL
done
reset.sh
