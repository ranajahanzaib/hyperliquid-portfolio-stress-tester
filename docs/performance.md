# Performance

The [local benchmark results](benchmark-results.md) record measured HTTP latency on the genuine `2025-12-15` sample. The report includes source file hashes, row counts, build profile, and the number of requests. Results depend on hardware and filesystem cache.

## Reproduce

Start the API with `make api` and load the date-aligned sample with `make data-sample`. From the repository root run

```sh
python3 scripts/benchmark.py 2025-12-15 --profile debug --runs 7
```

For a release API, start it with `cargo run --release --locked --bin stresslab` and pass `--profile release`. The script measures one warmup and the requested number of requests for each endpoint, including response decoding. Use `--api` to change the API address.

The benchmark reads local source files and performs no downloads. Record the machine and build profile when comparing runs. The nearest-rank p95 is coarse for small samples.

## Refresh screenshots

Start the API and dashboard, then load the `2025-12-15` snapshot locally. Install Chromium with `pnpm --dir apps/web exec playwright install chromium` and run

```sh
node scripts/capture-screenshots.cjs
```

Set `STRESSLAB_WEB_URL`, `STRESSLAB_SNAPSHOT_DATE`, or `STRESSLAB_BROWSER_PATH` when using a different address, snapshot, or browser executable. The overview and light-theme screenshots show a hypothetical five-market scenario assembled from positions across wallets in the selected snapshot. The scenario builder uses an illustrative position. The historical explorer shows data from the selected snapshot.
