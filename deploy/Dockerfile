# The examples' site (deploy/site, #175) as one static binary on an empty image. deploy.sh builds it on the developer's
# machine for linux/amd64, the instance's platform, and sends it to the instance with docker save and docker load: the
# instance, with its 2 GB, never compiles. The builder is pinned by its digest, the tag kept to be read; it is Rust's
# minimum supported version, on Alpine, whose musl links the binary statically, SQLite with it.
FROM rust:1.88-alpine@sha256:9dfaae478ecd298b6b5a039e1f2cc4fc040fc818a2de9aa78fa714dea036574d AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN CARGO_INCREMENTAL=0 cargo build --release --locked -p bails-site \
	&& install -D -m 755 target/release/bails-site /out/bails-site

# Nothing but the binary: no shell, no package manager, no other file. It runs as nobody (65534), on a read-only file
# system (compose.yaml), and listens on port 3000 of the network it shares with Caddy alone.
FROM scratch
COPY --from=build /out/bails-site /bails-site
USER 65534:65534
ENV BAILS_ADDR=0.0.0.0:3000
EXPOSE 3000
ENTRYPOINT ["/bails-site"]
