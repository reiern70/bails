# The Bails side of the benchmarks (#38) as one static binary on an empty image, as deploy/Dockerfile builds the
# examples' site.
FROM rust:1.100-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cd bench && CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/target CARGO_PROFILE_RELEASE_DEBUG=0 \
	CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --locked -p bench-bails

FROM scratch
COPY --from=build /target/release/bench-bails /bench-bails
ENTRYPOINT ["/bench-bails"]
