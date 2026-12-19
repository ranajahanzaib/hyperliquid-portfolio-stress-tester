use crate::{Position, SimulationRequest, SimulationResult, analytics, scenarios, simulate};
use axum::{Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use stresslab_domain::{Market, MarketId, ResolvedShock, StressScenario};

#[derive(Deserialize)]
pub struct PreviewRequest {
    scenario: StressScenario,
    positions: Vec<Position>,
    account_equity: Option<f64>,
    #[serde(default)]
    collateral_scope_verified: bool,
}

#[derive(Serialize)]
pub struct MarketPreview {
    market: String,
    venue: String,
    category: Option<String>,
    resolved: ResolvedShock,
}

#[derive(Serialize)]
pub struct Preview {
    result: SimulationResult,
    markets: Vec<MarketPreview>,
}

fn invalid(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

pub async fn preview(
    Json(request): Json<PreviewRequest>,
) -> Result<Json<Preview>, (StatusCode, String)> {
    calculate(request).map(Json)
}

fn calculate(request: PreviewRequest) -> Result<Preview, (StatusCode, String)> {
    scenarios::validate(&request.scenario).map_err(invalid)?;
    if request.positions.is_empty()
        || request.positions.len() > 5000
        || request.scenario.shocks.len() > 100
    {
        return Err(invalid(
            "Provide 1 to 5,000 positions and at most 100 shock rules.",
        ));
    }
    let categories = analytics::category_map();
    let mut markets = BTreeMap::new();
    let mut shocks = BTreeMap::new();
    for position in &request.positions {
        if markets.contains_key(&position.market) {
            continue;
        }
        let (venue, dex) = analytics::source_venue(&position.market);
        let id = if let Some((_, coin)) = position.market.split_once(':') {
            MarketId::hip3(&dex, coin)
        } else {
            MarketId::native(&position.market)
        }
        .map_err(|e| invalid(e.to_string()))?;
        let category = categories
            .get(&position.market.to_ascii_uppercase())
            .or_else(|| categories.get(&id.coin().to_ascii_uppercase()))
            .cloned();
        let market = Market {
            id,
            venue: venue.clone(),
            category: category.clone(),
            base_asset: None,
            quote_asset: None,
            source_fields: Default::default(),
        };
        let resolved = request
            .scenario
            .resolve_shock(&market)
            .map_err(|e| invalid(e.to_string()))?;
        shocks.insert(position.market.clone(), resolved.change);
        markets.insert(
            position.market.clone(),
            MarketPreview {
                market: position.market.clone(),
                venue,
                category,
                resolved,
            },
        );
    }
    let result = simulate(SimulationRequest {
        positions: request.positions,
        shocks,
        account_equity: request.account_equity,
        collateral_scope_verified: request.collateral_scope_verified,
    })
    .map_err(invalid)?;
    Ok(Preview {
        result,
        markets: markets.into_values().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_preview_reconciles_positions_and_equity() {
        let request: PreviewRequest = serde_json::from_value(serde_json::json!({
            "scenario": {"id": "test", "name": "Scoped", "shocks": [
                {"scope": {"kind": "global"}, "change": -0.1},
                {"scope": {"kind": "category", "value": "major"}, "change": -0.4},
                {"scope": {"kind": "venue", "value": "hyperliquid"}, "change": -0.2},
                {"scope": {"kind": "market", "value": {"kind": "native", "coin": "BTC"}}, "change": -0.3}
            ]},
            "positions": [
                {"market": "BTC", "size": 1, "entry_price": 100, "reference_price": 100},
                {"market": "ETH", "size": 1, "entry_price": 100, "reference_price": 100}
            ],
            "account_equity": 1000, "collateral_scope_verified": true
        })).unwrap();
        let preview = calculate(request).unwrap();
        assert!((preview.result.pnl_change + 50.0).abs() < 1e-9);
        assert!((preview.result.stressed_equity.unwrap() - 950.0).abs() < 1e-9);
        assert_eq!(preview.markets.len(), 2);
    }
}
