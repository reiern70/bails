#!/bin/sh
# Compiles the generated project of a sample, in the Dockerfile's build, and gathers the licenses of what is in it.
set -eu

cp Cargo.lock "target/admin/$1/"
cargo build --release --manifest-path "target/admin/$1/Cargo.toml" --target-dir /target \
	--config 'profile.release.opt-level=0' --config 'profile.release.package."*".opt-level=3' \
	--config 'profile.release.strip=true'

mkdir -p /licenses/bails
cp LICENSE NOTICE /licenses/bails/
for crate in "$CARGO_HOME"/registry/src/*/*/; do
	set -- $(find "$crate" -maxdepth 1 -type f \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'notice*' -o -iname 'copyright*' \))
	[ $# = 0 ] && continue
	mkdir -p "/licenses/$(basename "$crate")"
	cp "$@" "/licenses/$(basename "$crate")/"
done
