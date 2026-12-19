# Dataset and provenance

Source: [Hydromancer/hyperliquid-reservoir](https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir). StressLab discovers repository paths live through the Hugging Face dataset tree API and filters to `snapshots/positions_*.parquet`, `snapshots/account_values_*.parquet`, and `candles_1m/candles_1m_*.parquet`.

Discovery downloads no data. The dashboard offers an explicit date selection that downloads the matching positions and account-values snapshots plus one candle partition. The API stores each source file below `data/raw/` and returns its byte count and locally computed SHA-256. Full-history downloads are not automatic. The dashboard discovery uses the mutable `main` branch. The [ingestion pipeline](ingestion.md) resolves a commit SHA and stores schema and progress manifests for reproducible downloads.

The dataset contains multiple venues and market categories. Consumers must preserve venue and margin-mode boundaries. Snapshot dates are discrete points in time, not continuous state. Positions are signed; negative size is short. StressLab does not interpolate between snapshots.

Selected Parquet files are streamed locally, checked against the source SHA-256 when the repository supplies one, and inspected with DuckDB. Required columns are validated per configuration, and physical row counts and schemas are returned. Position summaries and wallet aggregates query the positions file. The wallet analytics endpoint also reads account-values rows and reports equity only when a unique collateral scope can be reconciled; ambiguous scopes remain unavailable.

The inspected source schema for snapshot `2025-12-15` had 198,684 position rows and these fields: `user VARCHAR`, `market VARCHAR`, `size DOUBLE`, `notional DOUBLE`, `entry_price DOUBLE`, `liquidation_price DOUBLE`, `leverage_type VARCHAR`, `leverage UINTEGER`, `funding_pnl DOUBLE`, `account_value DOUBLE`, and `account_mode VARCHAR`.

Its account-values file had 551,174 rows with `user`, `dex`, `collateral_token`, account and notional values, `account_mode`, `is_unified`, `pm_ratio`, `pm_avail_by_branch` (a list of structs), and `pm_total_account_value`. Its candle file had 260,258 rows with `minute TIMESTAMP WITH TIME ZONE`, `coin`, `dex`, `asset_class`, OHLC decimal values, and `volume`. Candle timestamps are timezone-aware; candle files include multiple asset classes, so downstream analysis must filter to relevant perpetual markets.
