# Benchmarks

The benchmarks of [#38](https://github.com/reiern70/bails/issues/38): the same big page in Bails (`bails/`) and in
Wicket (`wicket/`), the driver that follows their stateful flows (`driver/`), and `run.sh`, which builds them, runs
everything and writes the results into `results/<date>/`. What is measured, how, and the numbers:
[docs/benchmarks.md](../docs/benchmarks.md).

```sh
bench/run.sh                                    # everything
SERVERS=bails-memory SCENARIOS="new list" USERS=1 RUNS=3 bench/run.sh build latency
```

Before the first step that drives the pages (`latency`, `scaling`, `memory`, `alloc`, `profile`), `run.sh` has the
driver follow each scenario once on both servers (`check`, which can also be named alone), and stops, with why, when a
page no longer answers as the driver expects: the driver reads each link's event URL from its `href`, as the client
does, and sends the events as `docs/ajax-protocol.md` says, so a change of what the page writes or of how its events go
shows there first (#348).

`bench/run.sh build cluster` measures the Ajax clicks on two servers, Bails sharing Redis and Wicket replicating its
sessions between two Tomcats, and the bytes that move between them. It needs Docker, for Redis, and `ss`.

`bench/run.sh showcase` measures an ordinary application's pages, a data table, a form, a button and a list, with
PostgreSQL: in Bails, in Wicket on Jetty and in Wicket on Spring Boot (`wicket-spring/`), under loads of fixed rates too,
with the pauses of Wicket's collector. Its steps are in `showcase.sh`, and each can be named alone. It needs Docker.

`bench/lists/run.sh` times the lists that `cargo bails admin` generates, over a table of ten million rows, with the
queries of each step (#1768). It needs Docker, for PostgreSQL.

Before a release, `bench/run.sh regress` compares Bails' flows with those of the last release, `baseline.json`, and
fails when one is worse by more than a quarter; `bench/run.sh baseline` writes them there (#844).

The Rust side is a Cargo workspace of its own, outside Bails' workspace, so Bails' builds, tests and CI leave it out.
