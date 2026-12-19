#!/bin/sh
# Runs the admin demos on this machine, with Docker alone: bails-crudifier's applications for Pagila and AdventureWorks.
#   deploy/admin/demo.sh          builds them the first time, starts them and says where they are
#   deploy/admin/demo.sh pagila   the same with Pagila alone, which takes far less memory to build
#   deploy/admin/demo.sh reset    puts the data back as it was loaded
#   deploy/admin/demo.sh stop     stops them, keeping the data
#   deploy/admin/demo.sh remove   removes them with their data and their images
set -eu

cd "$(dirname "$0")"

case ${1:-start} in
start)
	# One after the other: each takes gigabytes.
	docker compose build pagila
	docker compose build adventureworks database
	docker compose up -d --wait
	echo "Pagila:         http://localhost:${PAGILA_PORT:-3101}"
	echo "AdventureWorks: http://localhost:${ADVENTUREWORKS_PORT:-3102}"
	echo "Sign in as demo, with the password demo."
	;;
pagila)
	docker compose build pagila database
	docker compose up -d --wait pagila
	echo "Pagila: http://localhost:${PAGILA_PORT:-3101}"
	echo "Sign in as demo, with the password demo."
	;;
reset)
	docker compose exec -T -e PGUSER=postgres -e PGOPTIONS=-cclient_min_messages=warning database reset.sh
	;;
stop)
	docker compose stop
	;;
remove)
	docker compose down --volumes --rmi all
	;;
*)
	echo "usage: deploy/admin/demo.sh [start|pagila|reset|stop|remove]" >&2
	exit 2
	;;
esac
