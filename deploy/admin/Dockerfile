# syntax=docker/dockerfile:1
# The admin demos (#864): the applications bails-crudifier writes for two public sample databases, and the PostgreSQL
# server that holds them, a target each: `database`, `pagila` and `adventureworks`. compose.yaml builds the three; all
# of it runs in Docker, with the repository as the build context `bails`.

# Pagila, the film rental (PostgreSQL License), at its last release for PostgreSQL 17.
FROM scratch AS pagila-data
ADD --chmod=644 --checksum=sha256:8ce358e4c8014087b85296694a0893887bd7a4190e3ce407f2721b86b98e5707 \
	https://raw.githubusercontent.com/devrimgunduz/pagila/fef9675714cfba1756df4719b5e36075a7ddf90e/pagila-schema.sql /
ADD --chmod=644 --checksum=sha256:fb81bec377687c83e11d2a24916ae28656d85550bf0ada798305bf7e2af9823b \
	https://raw.githubusercontent.com/devrimgunduz/pagila/fef9675714cfba1756df4719b5e36075a7ddf90e/pagila-data.sql /

# AdventureWorks, the bicycle maker (MIT License), its data as Microsoft publishes it, its schema for PostgreSQL from
# lorint/AdventureWorks-for-Postgres (MIT License).
FROM ruby:3-alpine@sha256:9dcabcff41be1383e226da7504827406e535d3b694763881608240759dc68cdc AS adventureworks-data
WORKDIR /data
ADD --checksum=sha256:58962e94ea386ef7cd3d8a08211bfd42a79d9b81bdd68fd4b6b0051de6c5bd42 \
	https://github.com/Microsoft/sql-server-samples/releases/download/adventureworks/AdventureWorks-oltp-install-script.zip data.zip
ADD --checksum=sha256:27f71c99365aa5f44dba5d3b7ca092a654fcf50e6931c4dbe96ba2a13f8b7e0e \
	https://raw.githubusercontent.com/lorint/AdventureWorks-for-Postgres/b474991f0df1c4bf55ca4735eb0254ca0709eed2/install.sql ./
ADD --checksum=sha256:f9c2575c21f1fc68ac9af655cb47d59ffbc1a85c1ae1b75312bb29994defa2b2 \
	https://raw.githubusercontent.com/lorint/AdventureWorks-for-Postgres/b474991f0df1c4bf55ca4735eb0254ca0709eed2/update_csvs.rb /scripts/
RUN unzip -q data.zip '*.csv' && rm data.zip && ruby /scripts/update_csvs.rb && chmod -R a+rX /data

FROM postgres:17-alpine@sha256:84962f84a57fd2e6333de040999ad81cb6497e10bbf428579955fec06c5db325 AS database
COPY --from=pagila-data / /samples/pagila/
COPY --from=adventureworks-data /data /samples/adventureworks/
COPY load.sh /docker-entrypoint-initdb.d/
COPY reset.sh /usr/local/bin/
HEALTHCHECK --interval=5s --start-period=5m CMD pg_isready -h 127.0.0.1 -U postgres

# The generator, `cargo bails admin`.
FROM rust:1.88-alpine@sha256:9dfaae478ecd298b6b5a039e1f2cc4fc040fc818a2de9aa78fa714dea036574d AS crudifier
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY --from=bails Cargo.toml Cargo.lock ./
COPY --from=bails crates/ crates/
COPY --from=bails examples/ examples/
COPY --from=bails deploy/site/ deploy/site/
COPY --from=bails docs/ docs/
ENV CARGO_INCREMENTAL=0
ARG CARGO_BUILD_JOBS
RUN cargo build --release --locked -p bails-crudifier --bin cargo-bails --target-dir /target

# The projects it writes from the two databases, loaded for this step alone.
FROM database AS projects
COPY --from=crudifier /target/release/cargo-bails /usr/local/bin/
COPY generate.sh every_page.rs /src/deploy/admin/
RUN export POSTGRES_PASSWORD=postgres DEMO_PASSWORD=demo \
	&& { docker-entrypoint.sh postgres > /tmp/postgres.log 2>&1 & } \
	&& until pg_isready -q -h 127.0.0.1 -U postgres; do \
		kill -0 $! || { tail -n 20 /tmp/postgres.log; exit 1; }; \
		sleep 1; \
	done \
	&& CARGO_BAILS=cargo-bails /src/deploy/admin/generate.sh postgres://postgres:postgres@127.0.0.1:5432

# The applications as static binaries, AdventureWorks' after Pagila's, whose crates it takes as they are. A project finds
# the crates four folders up, and starts from Bails' Cargo.lock. Its own code goes without optimization, which would take
# half an hour more.
FROM crudifier AS build-pagila
COPY --from=projects /src/target/admin/ target/admin/
COPY application.sh /usr/local/bin/
RUN application.sh pagila

FROM build-pagila AS build-adventureworks
RUN application.sh adventureworks

FROM scratch AS application
USER 65534:65534
ENV BAILS_ADDR=0.0.0.0:3000 BAILS_MODE=production
EXPOSE 3000
ENTRYPOINT ["/admin"]

FROM application AS pagila
COPY --from=build-pagila /target/release/pagila /admin

FROM application AS adventureworks
COPY --from=build-adventureworks /target/release/adventureworks /admin
