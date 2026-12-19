# Dataset ingestion

Run `make ingestion-setup` to install the Python dependencies. `make setup` also installs them. The pipeline uses Polars lazy scans and streaming Parquet output, then Arrow batches to write partitioned datasets.

## Select and inspect

```sh
make ingest INGEST_ARGS="--plan"
make ingest INGEST_ARGS="--date 2025-12-15 --inspect"
make ingest INGEST_ARGS="--date 2025-12-15 --market BTC --venue hyperliquid"
make ingest INGEST_ARGS="--start 2026-01-01 --end 2026-02-01 --kind candles_1m"
```

With no date selection, ingestion chooses the earliest available position snapshot date and any matching source files. Repeat `--date`, `--market`, `--venue`, or `--kind` to select multiple values. Market filters use the source market identifier, including the venue prefix when present. Native markets use the venue `hyperliquid`. Account values have no market field, so market filters leave account scopes intact. Candle output includes perpetual markets only.

The source catalog is resolved to a commit SHA before files are selected. Use `--revision <sha>` to repeat a run against the same revision. Planning lists the download size and available disk space. Inspection reads Parquet footers using HTTP range requests and checks the source schema before downloading data pages.

## Full ingestion

```sh
make data-full INGEST_ARGS="--plan"
make data-full CONFIRM_FULL=1
```

Full ingestion requires explicit confirmation. The space estimate reserves three times the source size for raw data and output, plus a default 1 GB reserve. Adjust the reserve with `--reserve-gb` after reviewing available space. Actual output size depends on compression and partition counts. Downloads use four workers by default. Set `--workers` to a value from 1 to 8.

## Outputs and recovery

- `data/raw/<revision>/` retains the original Parquet files. Downloads resume from partial files when the server supports ranges and validate the source SHA-256 when available.
- `data/processed/<revision>/<filter-id>/<kind>/` contains normalized rows partitioned by snapshot or candle date.
- `data/warehouse/<revision>/<filter-id>/<kind>/` adds venue and market partitions. Account values partition by date and venue.
- `data/manifests/plan-*.json` records the pinned file catalog and selection. `progress-*.json` records checksums, source schemas, warnings, row counts, output paths, and errors. Schema baselines are stored in `schema-*.json`.

Repeat the same command to resume. Completed files are reused after checksum validation. Missing output is regenerated. Separate filter IDs prevent filtered runs from overwriting unfiltered output. Query a single revision and filter ID at a time to avoid counting overlapping selections twice.

Normalization preserves source columns and adds provenance and partition columns. Duplicate position keys use account and market. Account keys use account, venue, collateral token, and account mode. Candle keys use UTC minute, coin, venue, and asset class. The first source row for each key is retained. Incompatible schema changes stop ingestion, while added or missing optional fields and nullability changes are recorded as warnings. Candle timestamps must fall on the date in the source filename.

The dashboard's download endpoint remains available for individual raw files. Its discovery uses the source's current branch. Use this pipeline when a pinned revision and normalized output are required.

## Local input

For an existing source tree with `snapshots/` and `candles_1m/`, use `--local-root <path>`. Local input is identified by a content fingerprint rather than a source commit. Set `--data-dir <path>` to write elsewhere.

Run `make ingestion-test` for the offline pipeline checks.
