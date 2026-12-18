# Saved reports and exports

Open **Reports** from the dashboard, or select **Create report** after running a scenario to carry its inputs into the report editor. Supply a portfolio identifier and scenario name, review the snapshot and dataset revision, and add any data-quality warnings. Prices and identifiers in the editor are caller supplied. A report does not independently verify the source of those inputs.

Saving runs the deterministic simulation and stores the inputs and results together in the SQLite database configured by `STRESSLAB_SCENARIO_DB`. Select a saved report to preview it and open its printable HTML. The preview includes the scenario definition, before/after metrics, position and market attribution, threshold distances, assumptions, warnings, model coverage, timestamp, and methodology links.

## API

- `POST /api/v1/reports` creates a report from the JSON below and returns its saved ID.
- `GET /api/v1/reports` lists saved reports newest first.
- `GET /api/v1/reports/{id}` returns the saved document.
- `GET /api/v1/reports/{id}/export/{format}` exports `html`, `pdf`, `csv`, `json`, `parquet`, or `svg`.

```json
{
  "portfolio_id": "example",
  "snapshot_id": "hypothetical",
  "dataset_revision": "user-supplied positions",
  "scenario_name": "BTC down 10%",
  "data_quality_warnings": ["Collateral scope is unverified"],
  "simulation": {
    "positions": [
      {"market": "BTC", "size": 0.5, "entry_price": 100, "reference_price": 100}
    ],
    "shocks": {"BTC": -0.1}
  }
}
```

Shocks are fractional changes. Equity is unavailable unless the request supplies positive `account_equity` and explicitly sets `collateral_scope_verified` to true. This is a caller assertion. Threshold distances hold the supplied liquidation price fixed and do not predict execution.

CSV and Parquet contain one row per position. The first row contains the complete saved document in `report_metadata_json`; subsequent rows leave that field empty or null. JSON contains the complete document. SVG exports the market P&L chart. PDF is generated with a standard PDF font and renders characters outside printable ASCII as question marks. Use HTML or JSON when exact Unicode text is required.
