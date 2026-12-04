# Architecture

```text
Hugging Face Dataset ── live file discovery ──> Rust Axum API
          │                                      │
          └── selected raw Parquet download ─────┘
                                                 │
                                deterministic Rust simulation
                                                 │
                                      Next.js dashboard
```

The application runs as a local Rust API and a Next.js App Router frontend. Simulation arithmetic and raw Parquet queries run in Rust through DuckDB. Schema checks are performed during selected downloads. Data normalization, partitioned Parquet/Arrow outputs, and SQLite metadata are not currently part of the data flow; see [capabilities and limitations](limitations.md).
