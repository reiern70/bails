# syntax=docker/dockerfile:1
# The admin demos (#864): the applications bails-crudifier writes for two public sample databases, and the PostgreSQL
# server that holds them. build.sh builds both: the target `database`, then, from the project generated from it, the
# target `admin` once per sample.

# Pagila, the film rental (PostgreSQL License), at its last release for PostgreSQL 17.
FROM scratch AS pagila
ADD --chmod=644 --checksum=sha256:8ce358e4c8014087b85296694a0893887bd7a4190e3ce407f2721b86b98e5707 \
	https://raw.githubusercontent.com/devrimgunduz/pagila/fef9675714cfba1756df4719b5e36075a7ddf90e/pagila-schema.sql /
ADD --chmod=644 --checksum=sha256:fb81bec377687c83e11d2a24916ae28656d85550bf0ada798305bf7e2af9823b \
	https://raw.githubusercontent.com/devrimgunduz/pagila/fef9675714cfba1756df4719b5e36075a7ddf90e/pagila-data.sql /

# AdventureWorks, the bicycle maker (MIT License), its data as Microsoft publishes it, its schema for PostgreSQL from
# lorint/AdventureWorks-for-Postgres (MIT License).
FROM ruby:3-alpine@sha256:9dcabcff41be1383e226da7504827406e535d3b694763881608240759dc68cdc AS adventureworks
WORKDIR /data
ADD --checksum=sha256:58962e94ea386ef7cd3d8a08211bfd42a79d9b81bdd68fd4b6b0051de6c5bd42 \
	https://github.com/Microsoft/sql-server-samples/releases/download/adventureworks/AdventureWorks-oltp-install-script.zip data.zip
ADD --checksum=sha256:27f71c99365aa5f44dba5d3b7ca092a654fcf50e6931c4dbe96ba2a13f8b7e0e \
	https://raw.githubusercontent.com/lorint/AdventureWorks-for-Postgres/b474991f0df1c4bf55ca4735eb0254ca0709eed2/install.sql ./
ADD --checksum=sha256:f9c2575c21f1fc68ac9af655cb47d59ffbc1a85c1ae1b75312bb29994defa2b2 \
	https://raw.githubusercontent.com/lorint/AdventureWorks-for-Postgres/b474991f0df1c4bf55ca4735eb0254ca0709eed2/update_csvs.rb /scripts/
RUN unzip -q data.zip '*.csv' && rm data.zip && ruby /scripts/update_csvs.rb && chmod -R a+rX /data

FROM postgres:17-alpine@sha256:84962f84a57fd2e6333de040999ad81cb6497e10bbf428579955fec06c5db325 AS database
COPY --from=pagila / /samples/pagila/
COPY --from=adventureworks /data /samples/adventureworks/
COPY load.sh /docker-entrypoint-initdb.d/
COPY reset.sh /usr/local/bin/
HEALTHCHECK --interval=5s --start-period=5m CMD pg_isready -h 127.0.0.1 -U postgres

# The application of one sample as a static binary. The build context `bails` is the repository, as build.sh hands it
# over, and `project` the generated project, which finds the crates four folders up.
FROM rust:1.88-alpine@sha256:9dfaae478ecd298b6b5a039e1f2cc4fc040fc818a2de9aa78fa714dea036574d AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY --from=bails Cargo.toml Cargo.lock ./
COPY --from=bails crates/ crates/
COPY --from=bails docs/ docs/
COPY --from=project . target/admin/sample/
ARG CARGO_BUILD_JOBS
RUN cd target/admin/sample && CARGO_INCREMENTAL=0 cargo build --release --target-dir /target \
	&& install -D -m 755 "/target/release/$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -1)" /out/admin

FROM scratch AS admin
COPY --from=build /out/admin /admin
USER 65534:65534
ENV BAILS_ADDR=0.0.0.0:3000 BAILS_MODE=production
EXPOSE 3000
ENTRYPOINT ["/admin"]
