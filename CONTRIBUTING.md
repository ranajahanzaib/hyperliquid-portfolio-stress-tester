# Contributing

Contributions that improve calculation correctness, data provenance, accessibility, reliability, or documentation are welcome.

## Development setup

Install the prerequisites listed in the [README](README.md), then run:

```sh
make setup
make test
make lint
make build
```

For browser tests, install Playwright Chromium once:

```sh
pnpm --dir apps/web exec playwright install chromium
pnpm --dir apps/web test:e2e
```

The browser tests require the local API and source discovery network access. They do not require a wallet, API key, or trading account.

## Pull requests

- Keep calculations deterministic and preserve signed quantities.
- Distinguish observed source values from inferred, assumed, and unavailable values.
- Include focused tests for changed behavior.
- Update user-facing documentation when behavior or setup changes.
- Do not include downloaded dataset partitions, credentials, or local test artifacts.
- Describe limitations and compatibility changes in the pull request.

Use GitHub issues for bug reports and feature proposals. Submit code changes through a pull request against `main`.
