# Local API

The API listens on `http://127.0.0.1:8787` by default and permits the local Next.js origins on port 3000. Configure it with `STRESSLAB_API_BIND`, `STRESSLAB_API_PORT`, and a comma-separated `STRESSLAB_WEB_ORIGINS` environment variable. Keep the bind address on loopback for local use. A non-loopback bind exposes the API and its dataset download route to other machines unless protected by network controls.

The web client reads `NEXT_PUBLIC_STRESSLAB_API_URL` at build time. A local example is provided in `apps/web/.env.example`; copy it to `apps/web/.env.local` when changing the API URL. The root `.env.example` lists API settings but is not loaded automatically by the Rust process; export the desired values in the shell before starting it.

| Method | Path                                | Behavior                                                                                |
| ------ | ----------------------------------- | --------------------------------------------------------------------------------------- |
| GET    | `/health`                           | Liveness check                                                                          |
| GET    | `/api/v1/dataset/discover`          | Live repository file catalog; no downloads                                              |
| POST   | `/api/v1/dataset/download`          | Downloads one allowlisted source Parquet path under `data/raw/`, returning SHA-256      |
| GET    | `/api/v1/snapshots/:date/summary`   | DuckDB summary over an already ingested positions snapshot                              |
| GET    | `/api/v1/snapshots/:date/positions` | Paginated position rows; optional exact `account` filter; `limit` max 500               |
| GET    | `/api/v1/snapshots/:date/accounts`  | Exposure-ranked wallet aggregates; optional substring `account` search; `limit` max 200 |
| GET    | `/api/v1/snapshots/:date/analytics?account=:wallet` | Collateral-aware metrics and portfolio breakdowns for one wallet |
| POST   | `/api/v1/simulations`               | Deterministic instantaneous shock simulation                                            |
| POST   | `/api/v1/prices/resolve`            | Resolve a reference price using snapshot mark, source notional/quantity, then completed candles |
| GET    | `/api/v1/scenarios`                  | List built-in presets and saved custom scenarios                                       |
| POST   | `/api/v1/scenarios`                  | Save a custom scenario                                                                |
| POST   | `/api/v1/scenarios/import`           | Import a scenario JSON document                                                       |
| POST   | `/api/v1/scenarios/preview`          | Resolve shock precedence for supplied markets before simulation                       |
| POST   | `/api/v1/scenarios/reset`            | Restore built-in presets to their original definitions                                |
| GET/PATCH/DELETE | `/api/v1/scenarios/:id`       | Read, update, or delete a saved scenario; built-ins can be edited but not deleted     |
| POST   | `/api/v1/scenarios/:id/duplicate`    | Duplicate a scenario as a custom scenario                                             |
| PATCH  | `/api/v1/scenarios/:id/rename`       | Rename a scenario                                                                     |
| GET    | `/api/v1/scenarios/:id/export`       | Export a scenario JSON document                                                       |
| GET    | `/api/v1/scenarios/:id/versions`     | List saved versions                                                                   |
| POST   | `/api/v1/scenarios/:id/versions/:version/restore` | Restore a prior version as a new version                              |

Example simulation body:

```json
{
  "positions": [
    { "market": "BTC", "size": 2, "entry_price": 100, "reference_price": 100 }
  ],
  "shocks": { "BTC": -0.1 }
}
```

The example is an API input illustration, not historical dataset content. Omit account equity unless the positions and account value are verified to share a collateral scope.

Snapshot summary and account-list endpoints read positions files named `data/raw/snapshots/positions_YYYY-MM-DD.parquet` and report source-notional-derived estimates, not verified mark-price valuations. The wallet analytics endpoint reads the matching account-values file when available and reports equity only for uniquely verified collateral scopes.

Price resolution accepts `snapshot_timestamp_ms` (Unix milliseconds UTC), optional `verified_snapshot_mark_price`, optional `position_notional` plus `absolute_quantity`, and optional one-minute candle `close` values with their `close_timestamp_ms`. A candle is eligible only when its close time is at or before the snapshot time; the newest eligible candle wins. The response identifies the source, observed timestamp, staleness in seconds, and whether the value was observed, inferred, or proxied. Invalid candidates are skipped, and no entry-price fallback is used. At most 100,000 candles are accepted per request.

The scenario library is stored in `data/stresslab.sqlite` by default; set `STRESSLAB_SCENARIO_DB` to choose another SQLite file. Built-in presets live in `scenarios/presets.json`. See [scenario library behavior](stress-scenarios.md) for the preview request and persistence rules.

The snapshot analytics endpoint requires an exact `account` wallet identifier. It returns gross/net/long/short exposure, effective leverage when equity is positive and verified, market concentration HHI, the largest position, and breakdowns by market, venue, side, configured leverage, margin mode, and category. Venue is inferred from a HIP-3 `dex:coin` market identifier; native markets use the empty source dex. Category assignments are editable in `config/market-categories.json`, and unmapped markets are reported as `unclassified`. Account values are joined only when one source row uniquely matches the derived collateral scope. Isolated and ambiguous scopes keep equity and leverage unavailable. See [portfolio analytics](portfolio-analytics.md) for the matching rules and formulas.

## Explorer queries

The application shell uses the following local endpoints.

| Method | Path | Behavior |
| --- | --- | --- |
| GET | `/api/v1/explorer/snapshots` | Lists locally available position snapshots and whether matching account values exist. |
| GET | `/api/v1/explorer/:date/:resource` | Queries `accounts`, `positions`, or `markets` from a local positions snapshot. |

Explorer queries accept `limit` (1–500), `offset`, `sort`, `direction` (`asc` or `desc`), `search`, and exact `account`, `market`, and `venue` filters. Responses include the total matching row count, available venues, and the requested page. Sort fields are allowlisted. A market prefix before a colon identifies its venue, and unprefixed markets use `hyperliquid`.

The summary, positions, and accounts endpoints also accept a `venue` filter. The web explorer keeps the selected snapshot, venue, search, sort, and page in the URL so a view can be shared with another local session using the same data.
