# StressLab

StressLab is a local research application for inspecting historical Hyperliquid perpetual positions and evaluating deterministic, hypothetical price shocks. It combines a Rust API and simulation engine with a Next.js dashboard and DuckDB queries over locally stored Parquet files.

StressLab does not connect to wallets, sign transactions, execute trades, or predict realized liquidation outcomes.

![StressLab Risk Overview Dashboard](docs/screenshots/overview.png)
_Risk overview of a hypothetical five-market scenario assembled from positions in the `2025-12-15` snapshot._

## Features

- Discover `positions`, `account_values`, and `candles_1m` files in the [Hyperliquid Reservoir dataset](https://huggingface.co/datasets/Hydromancer/hyperliquid-reservoir).
- Selectively download date-aligned source files with SHA-256 and Parquet schema checks.
- Query exposure summaries, wallet aggregates, and paginated historical positions from a downloaded snapshot.
- Enter signed long or short positions and run instantaneous market shock scenarios.
- View unavailable values explicitly when source data does not support a reliable calculation.
- Browse accounts, positions, and markets in the multi-page explorer with sortable tables, saved filters, and CSV export.
- Navigate with a collapsible sidebar, command palette, or mobile drawer. Use Ctrl or ⌘ K to open the palette.
- Use the dashboard in dark or light theme.

## Screenshots

### Historical Snapshot & Account Explorer

Query exposure summaries, wallet aggregates ranked by gross source notional, and paginated historical positions from locally stored Parquet snapshots via DuckDB.

![Historical Snapshot and Account Explorer](docs/screenshots/historical-explorer.png)

### Deterministic Scenario Workspace

Enter signed long or short positions with instantaneous market shock percentages and inspect incremental P&L, baseline vs. stressed gross exposure, and explicit equity-scope disclosures. The screenshot uses an illustrative position.

![Scenario Workspace Modal](docs/screenshots/scenario-builder.png)

### Light Theme

Switch between dark and light themes from the top bar.

![StressLab Light Theme](docs/screenshots/light-theme.png)

## Requirements

- Rust stable toolchain
- Node.js LTS and Corepack
- Internet access for dataset discovery and downloads

No cloud account or API key is needed.

## Run locally

Install dependencies and build the Rust service:

```sh
make setup
```

Start the API:

```sh
make api
```

In a second terminal, start the dashboard:

```sh
pnpm dev
```

Open [http://localhost:3000](http://localhost:3000). The API binds to `127.0.0.1:8787` by default. See [API configuration](docs/api.md) to change its bind address, port, or allowed web origins.

Docker Compose is also available:

```sh
docker compose up --build
```

It publishes the dashboard and API on loopback and stores downloaded data in the `stresslab-data` Docker volume.

To configure environment variables, use the names in `.env.example` for the API and copy `apps/web/.env.example` to `apps/web/.env.local` for the frontend. The Rust service reads environment variables from its process environment; it does not load `.env` files itself.

## Load a sample snapshot

With the API running, download and validate a small, date-aligned sample:

```sh
make data-sample
```

The sample command reports estimated download size and available disk space before downloading. With the native API, files are stored under `data/raw/`; Docker Compose stores them in the `stresslab-data` volume. Dataset files are excluded from version control. The dashboard can also download an explicitly selected snapshot. Discovery alone does not download files.

For pinned, resumable ingestion and partitioned warehouse output, run `make ingestion-setup` followed by `make ingest`. Full history requires explicit confirmation. See the [ingestion runbook](docs/ingestion.md).

## Development commands

```sh
make test
make lint
make build
pnpm --dir apps/web test:e2e
```

Playwright downloads its browser separately when needed. The CI workflow installs Chromium before running browser tests.

## Calculation model

For signed quantity `q`, baseline price `P0`, entry price `Pe`, and shock `s`, the simulation calculates:

```text
stressed_price = P0 × (1 + s)
incremental_pnl = q × (stressed_price - P0)
stressed_notional = abs(q) × stressed_price
unrealized_pnl = q × (price - Pe)
```

The calculation holds positions constant and excludes trading, fees, funding accrual, slippage, market impact, and liquidation execution. Snapshot position queries may infer a reference price from source notional and absolute size; this is not an exchange mark price. Account equity is withheld unless its collateral scope is verified against the included positions.

## Scope and limitations

The current application supports a local historical position explorer, conservative wallet-level account-value reconciliation, reference-price provenance resolution, persisted stress scenarios, and instantaneous stress calculations. Margin-aware liquidation estimates, historical replay, statistical risk, and several analytics pages from the broader project scope remain in progress. See [current capabilities and limitations](docs/limitations.md).

Snapshot files are discrete observations, not continuous account histories. Results are hypothetical and should not be interpreted as realized performance or exchange liquidation estimates.

## Documentation

- [Architecture](docs/architecture.md)
- [Data model](docs/data-model.md)
- [Dataset and provenance](docs/dataset.md)
- [Ingestion runbook](docs/ingestion.md)
- [Simulation methodology](docs/simulation-engine.md)
- [Portfolio analytics](docs/portfolio-analytics.md)
- [Margin model](docs/margin-model.md)
- [Liquidation proximity](docs/liquidation-proximity.md)
- [Stress scenarios](docs/stress-scenarios.md)
- [Historical replay](docs/historical-replay.md)
- [Statistical risk](docs/statistical-risk.md)
- [Performance and benchmarks](docs/performance.md)
- [Deployment](docs/deployment.md)
- [Testing](docs/testing.md)
- [API](docs/api.md)
- [Limitations](docs/limitations.md)
- [Contributing](CONTRIBUTING.md)
- [Security policy](.github/SECURITY.md)
- [Code of conduct](CODE_OF_CONDUCT.md)

## Data Rights

The Hyperliquid Reservoir dataset is a separate work with its own provenance and terms; consult its dataset card before redistribution. Parquet files are not included in this repository.

## License & Custom Work

[![Hire me](https://img.shields.io/badge/Open%20to%20work-work%40withrana.com-brightgreen)](mailto:work@withrana.com) [![LinkedIn](https://img.shields.io/badge/LinkedIn-workwithrana-0A66C2?style=flat&logo=linkedin&logoColor=white)](https://www.linkedin.com/in/workwithrana)
[![Upwork](https://img.shields.io/badge/Upwork-Hire%20Me-14A800?style=flat&logo=upwork&logoColor=white)](https://www.upwork.com/freelancers/~01bbcf6edb91a8df5f)
[![Contra](https://img.shields.io/badge/Contra-Hire%20Me-000000?style=flat)](https://contra.com/ranajahanzaib/)

**License:** MIT, see [LICENSE](LICENSE). Free for personal, academic, and commercial use.

**Author:** Rana Jahanzaib

**Need this built for your stack?** Email me what you're working on: work@withrana.com

## Reports

Create and preview saved scenario reports from the dashboard. See [report exports](docs/reports.md) for the API and available formats.

## Leverage and reverse stress

Open `/leverage` or `/reverse-stress` to explore hypothetical sensitivity matrices and stress targets. See [leverage and reverse stress](docs/leverage-reverse-stress.md) for formulas and API examples.

## Scenario workspace

Use `/stress-test` to build scenarios and `/compare` to compare saved scenarios. See the [workspace guide](docs/scenario-workspace.md) for data requirements and calculation assumptions.
