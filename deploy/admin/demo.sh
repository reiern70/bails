#!/bin/sh
# Runs the admin demos on this machine, with Docker alone: bails-crudifier's applications for Pagila and AdventureWorks.
#   deploy/admin/demo.sh               downloads their images the first time, starts them and says where they are
#   deploy/admin/demo.sh build         builds the images from this checkout instead, and starts them
#   deploy/admin/demo.sh build pagila  the same with Pagila alone, which takes far less memory
#   deploy/admin/demo.sh reset         puts the data back as it was loaded
#   deploy/admin/demo.sh stop          stops them, keeping the data
#   deploy/admin/demo.sh remove        removes them with their data and their images
set -eu

cd "$(dirname "$0")"

started() {
	echo "Pagila:         http://localhost:${PAGILA_PORT:-3101}"
	[ "${1:-}" = pagila ] || echo "AdventureWorks: http://localhost:${ADVENTUREWORKS_PORT:-3102}"
	echo "Sign in as demo, with the password demo."
}

case "${1:-start} ${2:-}" in
"start ")
	docker compose up -d --wait --no-build
	started
	;;
"build " | "build pagila")
	DEMO_PLATFORM=linux/$(docker version -f '{{.Server.Arch}}')
	export DEMO_PLATFORM
	# One after the other: each takes gigabytes.
	docker compose build pagila
	[ "${2:-}" = pagila ] || docker compose build adventureworks
	docker compose build database
	# shellcheck disable=SC2086
	docker compose up -d --wait --no-build ${2:-}
	started "${2:-}"
	;;
"reset ")
	docker compose exec -T -e PGOPTIONS=-cclient_min_messages=warning database reset.sh
	;;
"stop ")
	docker compose stop
	;;
"remove ")
	docker compose down --volumes --rmi all
	;;
*)
	echo "usage: deploy/admin/demo.sh [start|build [pagila]|reset|stop|remove]" >&2
	exit 2
	;;
esac
