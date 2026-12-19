#!/bin/sh
# Compiles the generated project of a sample, in the Dockerfile's build.
set -eu

cp Cargo.lock "target/admin/$1/"
cargo build --release --manifest-path "target/admin/$1/Cargo.toml" --target-dir /target \
	--config 'profile.release.opt-level=0' --config 'profile.release.package."*".opt-level=3'
