# Stress scenario library

The API embeds the defaults from `scenarios/presets.json` at build time and stores scenario documents and version history in SQLite at `data/stresslab.sqlite` by default. Rebuild the API after changing the checked-in defaults, then reset the presets to apply them to an existing database. Set `STRESSLAB_SCENARIO_DB` to select another database file.

Each shock is a decimal return (`-0.1` means -10%). Rules can target the whole portfolio, a venue, a category, or one canonical market identity. Resolution follows `Market > Venue > Category > Global`; the preview response includes the effective shock and the scope that selected it for every requested market. Duplicate rules at the same scope and invalid shock values are rejected.

## Preview

Send a scenario and the markets in scope to `POST /api/v1/scenarios/preview`:

```json
{
  "scenario": {
    "id": "sample",
    "name": "Sample scenario",
    "description": null,
    "shocks": [
      { "scope": { "kind": "global" }, "change": -0.1 },
      { "scope": { "kind": "market", "value": { "kind": "native", "coin": "BTC" } }, "change": -0.25 }
    ]
  },
  "markets": [
    { "id": { "kind": "native", "coin": "BTC" }, "venue": "hyperliquid", "category": "major" },
    { "id": { "kind": "native", "coin": "ETH" }, "venue": "hyperliquid", "category": "major" }
  ]
}
```

The response contains `market_id`, `shock`, and `source` for each market. A `null` source means no configured rule matched and a zero shock applies. Use the preview to review the resolved rules before submitting a simulation.

## Library operations

- `GET /api/v1/scenarios` lists presets and custom scenarios.
- `POST /api/v1/scenarios` creates a custom scenario. `POST /api/v1/scenarios/import` accepts the same JSON document.
- `GET /api/v1/scenarios/:id` reads a scenario; `PATCH` updates its name, description, or shocks.
- `PATCH /api/v1/scenarios/:id/rename` changes its name, and `POST /api/v1/scenarios/:id/duplicate` creates an editable custom copy.
- `GET /api/v1/scenarios/:id/export` returns the scenario JSON document.
- Every create and edit saves a version. `GET /api/v1/scenarios/:id/versions` lists history; `POST /api/v1/scenarios/:id/versions/:version/restore` restores a historical document as a new version.
- `DELETE /api/v1/scenarios/:id` deletes custom scenarios. Presets remain available and can be edited. `POST /api/v1/scenarios/reset` restores all built-in presets to their checked-in definitions and resets their version history; custom scenarios are preserved.

## Presets

The checked-in library includes broad correction, market crash, extreme capitulation, BTC-led selloff, ETH-led selloff, altcoin collapse, short squeeze, market divergence, and severe volatility scenarios. Their rules are editable through the scenario update endpoint.
