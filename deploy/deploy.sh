#!/bin/sh
# Builds the examples' site here and puts it online on the instance of Advanced Widgets' site:
#   deploy/deploy.sh ubuntu@<static-ip>
# The image is built on this machine, for linux/amd64 (the instance must say x86_64), and sent to the instance with
# docker save and docker load, as bails-site:incoming; the files of this folder go to /opt/bails, and start.sh starts the
# site there and gives Caddy its site file (see README.md). The instance never compiles, and nothing is pulled there.
set -eu

TARGET=${1:?usage: deploy/deploy.sh user@host}
DEPLOY=$(cd "$(dirname "$0")" && pwd)
ROOT=$(dirname "$DEPLOY")
REMOTE=/opt/bails

fail() {
	echo "deploy.sh: $*" >&2
	exit 1
}

ARCH=$(ssh "$TARGET" uname -m)
[ "$ARCH" = x86_64 ] || fail "the instance is $ARCH, the image is built for x86_64 (linux/amd64)"

docker buildx build --platform linux/amd64 --load --build-arg "BAILS_COMMIT=$(git -C "$ROOT" rev-parse --short HEAD)" -f "$DEPLOY/Dockerfile" -t bails-site:incoming "$ROOT"

# the folder of the site, the user's, made once
ssh "$TARGET" "[ -d $REMOTE ] || { sudo mkdir -p $REMOTE && sudo chown \"\$(id -u):\$(id -g)\" $REMOTE; }"

docker save bails-site:incoming | gzip | ssh "$TARGET" 'gunzip | docker load --quiet'
docker rmi bails-site:incoming > /dev/null

rsync -az "$DEPLOY/compose.yaml" "$DEPLOY/bails.caddy" "$DEPLOY/.env.example" "$DEPLOY/start.sh" "$TARGET:$REMOTE/"

ssh "$TARGET" "$REMOTE/start.sh"
