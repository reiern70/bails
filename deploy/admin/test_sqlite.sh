#!/bin/sh
# Generates the application of Chinook, the music store, from its file of SQLite, checks that it compiles without a
# warning, and opens every page of it (#1252).
set -eu

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
# Chinook (MIT License).
CHINOOK=https://raw.githubusercontent.com/lerocha/chinook-database/7f67772503d71ba90f19283c38e93923addb43fa
data=$(mktemp -d)
trap 'rm -rf "$data"' EXIT
curl -fsSL --retry 3 -o "$data/chinook.sqlite" "$CHINOOK/ChinookDatabase/DataSources/Chinook_Sqlite.sqlite"
echo "7651ba378ac2fcd0dfc3c66fb101f7a7eed3ba39a612ec642b96e20702061f15  $data/chinook.sqlite" | sha256sum -c --quiet
url=sqlite://$data/chinook.sqlite
rm -rf target/admin/chinook
${CARGO_BAILS:-cargo run -q --locked -p bails-crudifier --} bails admin --from "$url" --out target/admin/chinook \
	--name chinook --bails-path ../../.. --mcp --with-migrations
mkdir -p target/admin/chinook/tests
sed "s/sample_admin/chinook/" deploy/admin/every_page.rs > target/admin/chinook/tests/every_page.rs
cd target/admin/chinook
export CARGO_TARGET_DIR="${ADMIN_TARGET_DIR:-$ROOT/target/crudifier-shop}"
cargo clippy --workspace --all-targets -- -D warnings
DATABASE_URL=$url cargo test -- --nocapture
