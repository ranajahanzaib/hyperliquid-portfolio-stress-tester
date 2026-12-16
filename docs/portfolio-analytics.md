# Portfolio analytics

`GET /api/v1/snapshots/:date/analytics?account=:wallet` queries the selected positions Parquet file with DuckDB and returns one wallet's risk metrics and breakdowns. It also reads the matching account-values file when present.

## Exposure calculations

For each position, gross exposure is absolute source notional. Long and short exposures are non-negative subtotals based on the sign of `size`; net exposure is long minus short. Effective gross and net leverage divide gross exposure and absolute net exposure by verified positive equity. Zero or negative equity does not produce leverage. HHI is calculated from each market's share of total gross exposure. The largest position uses the largest absolute notional source row.

The response groups the same calculations by market, inferred venue, side, configured leverage, normalized margin mode, and configured category. Venue uses the source market's `dex:coin` prefix for HIP-3 and the empty source dex for native markets. Category labels come from `config/market-categories.json`; a market without a mapping is `unclassified`.

## Collateral scope matching

Position rows do not contain a collateral token, so the analytics endpoint never joins the repeated `account_value` on position rows. It matches the account-values file by the selected snapshot and wallet, then applies these conservative rules:

- Unified positions require exactly one `is_unified=true` account-values row.
- Cross positions require exactly one account-values row with the inferred dex, cross mode, and a unique collateral token.
- Portfolio-margin positions require exactly one portfolio-mode row with `pm_total_account_value`.
- Isolated positions remain unverified because the source account-values rows do not identify the isolated market scope.
- Unknown modes, missing rows, duplicate candidate rows, and non-finite equity remain unverified.

For accounts with multiple position scopes, equity is returned only when every scope resolves uniquely. The response includes each scope, matched collateral token when available, verification status, and reason. Gross and net exposures remain available even when equity is withheld.
