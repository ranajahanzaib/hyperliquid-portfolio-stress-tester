# Testing and checks

## Rust

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

The Rust tests cover simulation validation and arithmetic, snapshot liquidation thresholds, and API CORS behavior. Use `cargo test --workspace --locked` to include workspace members.

## Web

```sh
pnpm lint
pnpm typecheck
pnpm build
pnpm --dir apps/web exec playwright install chromium
pnpm --dir apps/web test:e2e
```

The Playwright configuration starts the API and web server on ports 8788 and 3004 by default. Override them with `STRESSLAB_TEST_API_PORT` and `STRESSLAB_TEST_WEB_PORT`. The browser workflow for live discovery requires network access or a local cached source catalog.

## Continuous integration

The CI workflow installs locked frontend dependencies, runs frontend checks and browser workflows, builds the API, then runs Rust formatting, Clippy, and tests. See `.github/workflows/ci.yml` for the current commands.
