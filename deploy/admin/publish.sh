#!/bin/sh
# Builds the demo's images from the commit checked out and publishes them at ghcr.io/reiern70, as that commit and as
# latest. The owner runs it, signed in with `docker login ghcr.io` and a token that may write packages.
set -eu

cd "$(dirname "$0")"
[ -z "$(git status --porcelain)" ] || { echo "publish.sh: commit the changes first" >&2; exit 1; }
DEMO_TAG=$(git rev-parse --short=12 HEAD)
export DEMO_TAG DEMO_PLATFORM=linux/amd64
for service in pagila adventureworks database; do
	docker compose build "$service"
done
for service in database pagila adventureworks; do
	image=ghcr.io/reiern70/crudifier-demo-$service
	docker tag "$image:$DEMO_TAG" "$image:latest"
	docker push "$image:$DEMO_TAG"
	docker push "$image:latest"
done
