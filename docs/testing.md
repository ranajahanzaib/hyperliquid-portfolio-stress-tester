# Testing and checks

## Rust

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The suite includes a recorded simulation fixture, property tests for P&L reconciliation, ordering and scaling, invalid numeric inputs, shock precedence, liquidation thresholds, margin tiers and reverse stress. Integration tests exercise the HTTP API, SQLite scenario history, and DuckDB queries over temporary Parquet data.

## Ingestion

```sh
python -m pip install -r requirements-ingestion.txt
python -m unittest discover -s tests -p 'test_ingest.py'
```

Tests use temporary directories and mocked downloads to check schema validation, retries, deduplication, interrupted normalization, resumption, and concurrent ingestion protection.

## Web

```sh
pnpm install --frozen-lockfile
pnpm lint
pnpm typecheck
pnpm build
pnpm --dir apps/web exec playwright install chromium
pnpm --dir apps/web test:e2e --workers=2
```

Playwright starts the API and production web server on ports 8788 and 3004 by default. Override them with `STRESSLAB_TEST_API_PORT` and `STRESSLAB_TEST_WEB_PORT`. Browser tests cover dashboard, explorer, scenario and report workflows. Accessibility scans use axe-core WCAG 2.2 A/AA rules across all routes at desktop, tablet and mobile sizes, with additional checks for dialogs and theme changes.

Automated scans cannot establish full WCAG conformance. For manual review, navigate each route with a keyboard, verify visible focus and logical order, check dialog dismissal and focus restoration, and review content at 200% zoom with a screen reader.

## Continuous integration

The CI workflow runs ingestion tests, frontend checks, browser workflows, and workspace Rust checks. See `.github/workflows/ci.yml` for the commands.
