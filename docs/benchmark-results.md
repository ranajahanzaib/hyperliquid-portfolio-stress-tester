# Local snapshot benchmark

Measured 2026-12-17 01:58 UTC on Darwin arm64 with the debug API build.
Snapshot `2025-12-15` contains 198,684 positions across 66,456 accounts and 214 markets.

## Source files

- `positions_2025-12-15.parquet` (8,202,834 bytes), SHA-256 `4ebae7fb740d8d9edb4bd0dfea817d1390689a6225c1b0564505ccf610b9c757`
- `account_values_2025-12-15.parquet` (16,372,913 bytes), SHA-256 `2c17755b35f10b5cc97727427cad442fb4dd2421dd7ca493171d3c7a0c2fd163`

## HTTP latency

One warmup and 7 measured requests per endpoint, including JSON decoding. Each request opens its own DuckDB connection. Times depend on hardware, build profile and filesystem cache.

| Endpoint | Median (ms) | p95 (ms) |
| --- | ---: | ---: |
| Snapshot summary | 377.3 | 382.3 |
| Position page (100 rows) | 213.3 | 237.7 |
| Account ranking (50 rows) | 866.1 | 891.0 |
| Wallet analytics | 246.6 | 266.0 |
