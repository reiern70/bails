# The examples' site (deploy/site, #175) as one static binary on an empty image. deploy.sh builds it on the developer's
# machine for linux/amd64, the instance's platform, and sends it to the instance with docker save and docker load: the
# instance, with its 2 GB, never compiles. The builder is pinned by its digest, the tag kept to be read; it is the
# minimum Rust version of the site, whose sqlx needs it (#1686), on Alpine, whose musl links the binary statically, SQLite
# with it.
FROM rust:1.94-alpine@sha256:77237dd363a0b127bb5ef532c2d64c0deb380b738e43a9c4bdac73398d6d0a08 AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
ARG BAILS_COMMIT=
RUN BAILS_COMMIT=$BAILS_COMMIT CARGO_INCREMENTAL=0 cargo build --release --locked -p bails-site \
	&& install -D -m 755 target/release/bails-site /out/bails-site \
	&& install -d -m 700 /out/files/data

# Nothing but the binary, and the empty folder /data of the files the album and the claims keep (#200), nobody's own
# and readable by nobody alone, where compose.yaml mounts a volume, which takes its owner and mode: no shell, no package
# manager, no other file. It runs as nobody (65534), on a read-only
# file system (compose.yaml), and listens on port 3000 of the network it shares with Caddy alone.
FROM scratch
COPY --from=build /out/bails-site /bails-site
COPY --from=build --chown=65534:65534 /out/files/ /
USER 65534:65534
ENV BAILS_ADDR=0.0.0.0:3000
ENV BAILS_SITE_FILES=/data
EXPOSE 3000
ENTRYPOINT ["/bails-site"]
