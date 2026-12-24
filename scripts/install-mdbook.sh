#!/bin/sh
# Puts the mdBook the guide is built with on the PATH of a GitHub runner: the release of this version, checked by its
# hash. CI and the workflow that publishes the guide run it. On a machine of your own:
# cargo install mdbook --version 0.5.4 --locked
set -eu

VERSION=0.5.4
SHA256=5222beabd3e37dc5be0d18ff99b79058469354db5c220153a1b92db5ba12be89

archive="mdbook-v$VERSION-x86_64-unknown-linux-musl.tar.gz"
folder="$RUNNER_TEMP/mdbook"
mkdir -p "$folder"
curl -sSfL --retry 3 -o "$folder/$archive" \
	"https://github.com/rust-lang/mdBook/releases/download/v$VERSION/$archive"
echo "$SHA256  $folder/$archive" | sha256sum -c -
tar -xzf "$folder/$archive" -C "$folder"
rm "$folder/$archive"
echo "$folder" >> "$GITHUB_PATH"
"$folder/mdbook" --version
