# Current capabilities and limitations

StressLab currently provides a local Rust stress calculation API, live Hugging Face file discovery, selected raw Parquet download and schema validation, persisted scenario management, provenance-aware price resolution, and DuckDB-backed wallet snapshot analytics.

- Selected raw Parquet files are schema-inspected and required columns checked with DuckDB. Historical summary, account, position, and portfolio analytics queries run on raw source files. The ingestion pipeline also produces normalized, deduplicated Parquet datasets.
- Historical position rows can be read into the dashboard from a locally downloaded snapshot. The API exposes gross, signed net, long and short source notional plus estimated unrealized PnL, paginated position records, searchable per-wallet exposure groups, and a collateral-aware portfolio analytics endpoint. Source notional divided by absolute size is used as an inferred reference price and is explicitly not represented as an exchange mark.
- The scenario workspace can load complete locally available account snapshots up to the simulation limit. The example portfolio uses hypothetical positions.
- Wallet analytics attempts conservative collateral-scope joins. Equity and effective leverage remain withheld for isolated, unknown, missing, or ambiguous scopes.
- Scenario reference prices can be entered by the user or loaded as estimates from source notional and size. A candle-aware reference-price resolver is available as a standalone API; snapshot analytics does not yet apply candle history automatically.
- Reported liquidation distance is available only when a liquidation threshold is supplied to the simulation API. Margin-aware liquidation estimates and maintenance tiers are not implemented.
- Historical replay and statistical risk are not implemented. The scenario workspace compares saved scenarios on a shared portfolio. Leverage sensitivity and reverse stress use hypothetical inputs and margin schedules; see [the methodology](leverage-reverse-stress.md).
- The ingestion pipeline records progress and schemas in JSON manifests. Dashboard queries still use raw Parquet rather than the normalized warehouse.
- The HTTP API exposes health, dataset discovery, selected-file download, snapshot summaries and reads, portfolio analytics, reference-price resolution, scenario management, deterministic simulation, report exports, leverage sensitivity, and reverse stress routes. OpenAPI, rate limiting, structured operational metrics, and job management are unavailable.
- The current implementation does not meet the full scope of a historical portfolio risk platform.

The interface reports unavailable values instead of filling gaps with synthetic data.
