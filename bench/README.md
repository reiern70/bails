# Benchmarks

The benchmarks of [#38](https://github.com/reiern70/bails/issues/38): the same big page in Bails (`bails/`) and in
Wicket (`wicket/`), the driver that follows their stateful flows (`driver/`), and `run.sh`, which builds them, runs
everything and writes the results into `results/<date>/`. What is measured, how, and the numbers:
[docs/benchmarks.md](../docs/benchmarks.md).

```sh
bench/run.sh                                    # everything
SERVERS=bails-memory SCENARIOS="new list" USERS=1 RUNS=3 bench/run.sh build latency
```

The Rust side is a Cargo workspace of its own, outside Bails' workspace, so Bails' builds, tests and CI leave it out.
