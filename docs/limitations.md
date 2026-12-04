# Current capabilities and limitations

StressLab currently provides a local Rust stress calculation API, live Hugging Face file discovery, selected raw Parquet download and schema validation, plus DuckDB-backed historical snapshot summaries and paginated position reads for downloaded position files.

- Selected raw Parquet files are schema-inspected and required columns checked with DuckDB. Historical summary, account, and position queries run on raw source files; normalized warehouse generation and deduplication are not available.
- Historical position rows can be read into the dashboard from a locally downloaded snapshot. The API exposes gross, signed net, long and short source notional plus estimated unrealized PnL, paginated position records, and searchable per-wallet exposure groups. Source notional divided by absolute size is used as an inferred reference price and is explicitly not represented as an exchange mark. Account-value records are not yet joined to positions; account equity remains unavailable.
- The scenario builder still accepts user-entered positions; selected historical position rows cannot yet be loaded directly into the simulator.
- Account equity and effective leverage are withheld because verified collateral-scope joins are not implemented.
- Scenario reference prices must be entered by the user. Historical snapshot analytics also show a separately labeled estimate from source notional and size. Candle-based as-of price resolution is not implemented.
- Reported liquidation distance is available only when a liquidation threshold is supplied to the simulation API. Margin-aware liquidation estimates and maintenance tiers are not implemented.
- Historical replay, statistical risk, reverse stress, scenario persistence/comparison, and report exports are not implemented.
- Polars, Arrow transformations, Parquet normalization, deduplication, partitioned warehouse output, and SQLite metadata are not integrated. DuckDB runs snapshot aggregates and paginated queries over raw Parquet.
- The HTTP API currently exposes health, dataset discovery, selected-file download, position-snapshot summary, account and position reads, and deterministic simulation routes. OpenAPI, rate limiting, structured operational metrics, and job management are unavailable.
- Scenario persistence and advanced analyses remain unavailable. The current implementation does not meet the full scope of a historical portfolio risk platform.

The interface reports unavailable values instead of filling gaps with synthetic data.
