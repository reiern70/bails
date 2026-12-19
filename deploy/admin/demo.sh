#!/bin/sh
# Runs the admin demos on this machine, with Docker alone: bails-crudifier's applications for Pagila and AdventureWorks.
#   deploy/admin/demo.sh          builds them the first time, starts them and says where they are
#   deploy/admin/demo.sh reset    puts the data back as it was loaded
#   deploy/admin/demo.sh stop     stops them, keeping the data
#   deploy/admin/demo.sh remove   removes them with their data and their images
set -eu

cd "$(dirname "$0")"

case ${1:-start} in
start)
	docker compose build
	docker compose up -d --wait
	echo "Pagila:         http://localhost:${PAGILA_PORT:-3101}"
	echo "AdventureWorks: http://localhost:${ADVENTUREWORKS_PORT:-3102}"
	echo "Sign in as demo, with the password demo."
	;;
reset)
	docker compose exec -T -e PGUSER=postgres database reset.sh
	;;
stop)
	docker compose stop
	;;
remove)
	docker compose down --volumes --rmi all
	;;
*)
	echo "usage: deploy/admin/demo.sh [start|reset|stop|remove]" >&2
	exit 2
	;;
esac
