#!/bin/sh
# Bails is the core; Antilia Widgets for Rust (antilia-widgets) is a layer on top of it (#225). This fails when a core
# crate depends on antilia-widgets, in any of its features and as a dependency of any kind (normal, build or dev), or
# when a core crate or the JavaScript client names Antilia. CI runs it; it needs cargo and the lock file only.
set -eu

cd "$(dirname "$0")/.."

CORE="bails bails-template bails-macros bails-axum bails-actix bails-rocket bails-poem bails-salvo bails-test bails-sqlx bails-redis"
failed=0

for crate in $CORE; do
	if cargo tree --locked -p "$crate" --all-features -e normal,build,dev --prefix none --format '{p}' \
		| grep -q '^antilia-widgets '; then
		echo "check-layers: $crate depends on antilia-widgets" >&2
		failed=1
	fi
	named=$(grep -rIil 'antilia' "crates/$crate" --exclude-dir=target || true)
	if [ -n "$named" ]; then
		echo "check-layers: $crate names Antilia in:" >&2
		echo "$named" >&2
		failed=1
	fi
done

named=$(grep -rIil 'antilia' client --exclude-dir=node_modules --exclude-dir=dist || true)
if [ -n "$named" ]; then
	echo "check-layers: the client names Antilia in:" >&2
	echo "$named" >&2
	failed=1
fi

if [ "$failed" -ne 0 ]; then
	echo "check-layers: the core crates and the client know nothing of antilia-widgets; see README.md, Crates" >&2
	exit 1
fi
echo "check-layers: the core crates and the client know nothing of antilia-widgets"
