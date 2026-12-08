#!/bin/sh
# Starts the version deploy.sh sent to /opt/bails, on the server; deploy.sh runs it over SSH. It needs Advanced Widgets'
# site there first, in /opt/antilia-widgets, with its Caddy importing the folder sites (AW #208): Bails' examples are
# served by that Caddy, through the internal network caddy-sites. No value of .env is ever printed; none is a secret.
#
# The image arrives as bails-site:incoming; the one running before is kept as bails-site:previous, to go back to (see
# README.md). Caddy's site file goes into the folder sites only once the site runs, and only when Caddy validates the
# whole configuration with it: else the previous file is put back and start.sh fails, so that a bad site file never
# reaches Advanced Widgets' Caddy, nor breaks its next deployment.
set -eu

cd "$(dirname "$0")"

AW=${AW_DIR:-/opt/antilia-widgets}
SITES="$AW/sites"

fail() {
	echo "start.sh: $*" >&2
	exit 1
}

[ -f "$AW/compose.yaml" ] && [ -f "$AW/Caddyfile" ] \
	|| fail "Advanced Widgets' site is not in $AW: deploy it first"
grep -q '^import /etc/caddy/sites/\*\.caddy' "$AW/Caddyfile" \
	|| fail "the Caddyfile in $AW does not import the folder sites: deploy Advanced Widgets' site of AW #208 first"

# .env, readable by its owner alone from the start: made from the example the first time; its empty values keep the
# defaults, but the site's own host, BAILS_SITE_DOMAIN, which must be filled in (#222): the site writes its links and the
# domain of its cookie from it alone. Its value is not printed.
if [ ! -f .env ]; then
	install -m 600 .env.example .env
	echo "start.sh: made .env from .env.example"
fi
chmod 600 .env
domain=$(sed -n 's/^BAILS_SITE_DOMAIN=[[:space:]]*//p' .env | tail -n 1 | tr -d "[:space:]\"'")
[ -n "$domain" ] \
	|| fail "BAILS_SITE_DOMAIN is empty in $(pwd)/.env: fill in the site's own host, bails.<domain>, as in bails.caddy"

# the network Caddy reaches the other sites on, internal, as Advanced Widgets' start.sh makes it
docker network inspect caddy-sites > /dev/null 2>&1 || docker network create --internal caddy-sites > /dev/null

# the image deploy.sh loaded: the one running before kept as previous
if docker image inspect bails-site:incoming > /dev/null 2>&1; then
	if docker image inspect bails-site:latest > /dev/null 2>&1; then
		docker tag bails-site:latest bails-site:previous
	fi
	docker tag bails-site:incoming bails-site:latest
	docker rmi bails-site:incoming > /dev/null
fi
docker image inspect bails-site:latest > /dev/null 2>&1 || fail "there is no image bails-site: run deploy.sh"

docker compose up -d --remove-orphans

# Caddy's site file: the one there kept as bails.caddy.previous, out of the glob *.caddy that Caddy imports; the new
# one validated with the whole configuration, in a container of its own, and put back when Caddy refuses it; Caddy
# reloaded only after it passed
aw_compose() {
	(cd "$AW" && docker compose "$@")
}
mkdir -p "$SITES"
if ! cmp -s bails.caddy "$SITES/bails.caddy"; then
	if [ -f "$SITES/bails.caddy" ]; then
		cp -p "$SITES/bails.caddy" "$SITES/bails.caddy.previous"
	else
		rm -f "$SITES/bails.caddy.previous"
	fi
	cp bails.caddy "$SITES/bails.caddy"
	if ! aw_compose run --rm --no-deps -T caddy caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile; then
		if [ -f "$SITES/bails.caddy.previous" ]; then
			mv "$SITES/bails.caddy.previous" "$SITES/bails.caddy"
		else
			rm -f "$SITES/bails.caddy"
		fi
		fail "Caddy refused bails.caddy: the previous site file is back, Caddy was not reloaded"
	fi
	aw_compose exec -T caddy caddy reload --config /etc/caddy/Caddyfile --adapter caddyfile
	echo "start.sh: Caddy serves the new bails.caddy"
fi

docker image prune -f > /dev/null
docker compose ps
