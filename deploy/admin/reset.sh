#!/bin/sh
# Puts each sample back as it was loaded: a copy of its seed takes its place, with the audit log and the saved
# views empty. The applications connect again on their own.
set -eu

export PGUSER="${PGUSER:-postgres}"
export PGOPTIONS=-cclient_min_messages=warning

for sample in pagila adventureworks; do
	psql -q -v ON_ERROR_STOP=1 -d postgres -c "drop database if exists ${sample}_next with (force)" \
		-c "create database ${sample}_next template ${sample}_seed"
	if [ "$(psql -Atd postgres -c "select count(*) from pg_database where datname = '$sample'")" = 1 ]; then
		# The application creates these tables of its own only when it starts.
		if [ "$(psql -Atd "$sample" -c "select count(*) from pg_class where relname in ('bails_audit', 'bails_view')")" != 0 ]; then
			pg_dump --schema-only -t '*.bails_audit' -t '*.bails_view' "$sample" \
				| psql -q -v ON_ERROR_STOP=1 -o /dev/null -d "${sample}_next"
		fi
	fi
	psql -q -v ON_ERROR_STOP=1 -d postgres -c "drop database if exists $sample with (force)" \
		-c "alter database ${sample}_next rename to $sample"
done
