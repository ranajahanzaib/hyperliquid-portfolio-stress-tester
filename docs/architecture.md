# Architecture

```text
Hugging Face dataset
        │ discovery and selected downloads
        ▼
Rust Axum API ── raw Parquet files ── DuckDB queries
        │
        ├── deterministic simulation and price resolution
        ├── scenario library ── SQLite
        │
        ▼
Next.js dashboard
```

The API discovers source files, validates selected downloads, and queries local snapshots with DuckDB. Wallet analytics matches account-value rows to position scopes when the source identifies a unique match. The simulation holds signed quantities fixed and applies explicit shocks.

The `crates/domain` workspace member holds storage independent models and shock precedence. The API currently lives in `src`, with separate modules for analytics, pricing, liquidation proximity, and scenarios. SQLite stores scenario documents and their versions. Presets are embedded from `scenarios/presets.json` when the API is built.

The Next.js application calls the local API from the browser. The API address is configured at web build time. See [deployment](deployment.md) for native and container operation, [data model](data-model.md) for identities, and [limitations](limitations.md) for unfinished capabilities.
