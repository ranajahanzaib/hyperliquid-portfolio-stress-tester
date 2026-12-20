use super::*;
use proptest::prelude::*;
use serde_json::{Value, json};

fn position(market: &str, size: f64, price: f64) -> Position {
    Position {
        market: market.into(),
        size,
        entry_price: price,
        reference_price: price,
        liquidation_price: None,
        venue: None,
    }
}

fn run(positions: Vec<Position>, shocks: BTreeMap<String, f64>) -> SimulationResult {
    simulate(SimulationRequest {
        positions,
        shocks,
        account_equity: Some(1000.0),
        collateral_scope_verified: true,
    })
    .unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-8 * expected.abs().max(1.0),
        "actual {actual}, expected {expected}"
    );
}

#[test]
fn golden_simulation_matches_recorded_values() {
    let fixture: Value =
        serde_json::from_str(include_str!("../tests/fixtures/simulation-golden.json")).unwrap();
    let request: SimulationRequest = serde_json::from_value(fixture["request"].clone()).unwrap();
    let result = simulate(request).unwrap();
    let expected = &fixture["expected"];
    close(
        result.baseline_gross,
        expected["baseline_gross"].as_f64().unwrap(),
    );
    close(
        result.stressed_gross,
        expected["stressed_gross"].as_f64().unwrap(),
    );
    close(
        result.net_exposure,
        expected["net_exposure"].as_f64().unwrap(),
    );
    close(result.pnl_change, expected["pnl_change"].as_f64().unwrap());
    assert_eq!(result.baseline_equity, expected["baseline_equity"].as_f64());
    close(
        result.stressed_equity.unwrap(),
        expected["stressed_equity"].as_f64().unwrap(),
    );
    for (market, pnl) in result.market_pnl {
        close(pnl, expected["market_pnl"][market].as_f64().unwrap());
    }
    assert_eq!(result.positions[0].threshold_crossed_stressed, Some(false));
}

#[test]
fn invalid_equity_and_nonfinite_inputs_are_rejected() {
    for equity in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let request = SimulationRequest {
            positions: vec![position("BTC", 1.0, 100.0)],
            shocks: BTreeMap::new(),
            account_equity: Some(equity),
            collateral_scope_verified: true,
        };
        assert!(simulate(request).is_err());
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            simulate(SimulationRequest {
                positions: vec![position("BTC", value, 100.0)],
                shocks: BTreeMap::new(),
                account_equity: None,
                collateral_scope_verified: false,
            })
            .is_err()
        );
        assert!(
            simulate(SimulationRequest {
                positions: vec![position("BTC", 1.0, 100.0)],
                shocks: [("BTC".into(), value)].into(),
                account_equity: None,
                collateral_scope_verified: false,
            })
            .is_err()
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn pnl_reconciles_and_is_order_invariant(
        sizes in prop::collection::vec(-100i32..101, 1..40),
        shock in -0.9f64..2.0,
    ) {
        let positions: Vec<_> = sizes.iter().map(|&size| position("BTC", size as f64, 100.0)).collect();
        let shocks: BTreeMap<_, _> = [("BTC".into(), shock)].into();
        let result = run(positions.clone(), shocks.clone());
        let reversed = run(positions.into_iter().rev().collect(), shocks);
        let expected = sizes.iter().map(|&v| v as f64 * 100.0 * shock).sum::<f64>();
        close(result.pnl_change, expected);
        close(result.positions.iter().map(|p| p.pnl_change).sum(), result.pnl_change);
        close(result.pnl_change, reversed.pnl_change);
        close(result.stressed_equity.unwrap(), 1000.0 + expected);
    }
    #[test]
    fn scaling_positions_scales_exposure_and_pnl(
        size in -100i32..101, scale in 1u32..20, shock in -0.9f64..2.0,
    ) {
        let shocks: BTreeMap<_, _> = [("BTC".into(), shock)].into();
        let base = run(vec![position("BTC", size as f64, 100.0)], shocks.clone());
        let scaled = run(vec![position("BTC", size as f64 * scale as f64, 100.0)], shocks);
        close(scaled.pnl_change, base.pnl_change * scale as f64);
        close(scaled.baseline_gross, base.baseline_gross * scale as f64);
        close(scaled.net_exposure, base.net_exposure * scale as f64);
    }
}

#[test]
fn price_resolution_respects_provenance_and_completed_candles() {
    let request = json!({"snapshot_timestamp_ms": 10000, "verified_snapshot_mark_price": 110,
        "position_notional": -200, "absolute_quantity": 2,
        "candles": [{"close_timestamp_ms": 9000, "close": 95}, {"close_timestamp_ms": 11000, "close": 500}]});
    let resolve = |v| pricing::resolve_reference_price(serde_json::from_value(v).unwrap());
    assert_eq!(
        resolve(request.clone()).source,
        pricing::PriceSource::SnapshotMark
    );
    let mut inferred = request.clone();
    inferred["verified_snapshot_mark_price"] = Value::Null;
    assert_eq!(resolve(inferred.clone()).price, Some(100.0));
    inferred["absolute_quantity"] = json!(0);
    let candle = resolve(inferred);
    assert_eq!(candle.source, pricing::PriceSource::CompletedCandle);
    assert_eq!(candle.price, Some(95.0));
    assert_eq!(candle.staleness_seconds, Some(1.0));
    assert_eq!(resolve(json!({"snapshot_timestamp_ms": -1})).price, None);
}

#[tokio::test]
async fn reverse_solver_crosses_progressive_margin_tiers() {
    let request = serde_json::from_value(json!({
        "equity": 100, "positions": [{"market":"BTC","quantity":1,"reference_price":1000}],
        "vector":{"type":"uniform","direction":-1},
        "margin_tiers":[{"up_to":500,"rate":0.05},{"up_to":null,"rate":0.1}],
        "max_shock":0.9
    }))
    .unwrap();
    let result = stress_lab::reverse(Json(request)).await.unwrap().0;
    close(result.baseline_margin, 75.0);
    let margin = result
        .targets
        .iter()
        .find(|t| t.target == "Margin buffer exhaustion")
        .unwrap();
    close(margin.shock.unwrap(), 25.0 / 900.0);
    close(margin.margin_buffer.unwrap(), 0.0);
    let zero = result
        .targets
        .iter()
        .find(|t| t.target == "Zero equity")
        .unwrap();
    close(zero.shock.unwrap(), 0.1);
}

#[tokio::test]
async fn api_validates_requests_and_persists_scenarios() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(AppState {
        client: reqwest::Client::new(),
        scenario_db_path: dir.path().join("test.sqlite"),
    });
    let app = build_router(state, vec![]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let base = format!("http://{address}");
    assert!(
        client
            .get(format!("{base}/health"))
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    let invalid = client
        .post(format!("{base}/api/v1/simulations"))
        .json(&json!({"positions":[],"shocks":{}}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let invalid_price = client
        .post(format!("{base}/api/v1/prices/resolve"))
        .json(&json!({"snapshot_timestamp_ms":-1}))
        .send()
        .await
        .unwrap();
    assert_eq!(invalid_price.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let list = client
        .get(format!("{base}/api/v1/scenarios"))
        .send()
        .await
        .unwrap();
    assert!(list.status().is_success());
    let records: Value = list.json().await.unwrap();
    assert!(records.as_array().is_some_and(|r| !r.is_empty()));
    assert!(dir.path().join("test.sqlite").exists());
    let scenario = json!({"id":"integration-test","name":"Integration test","shocks":[
        {"scope":{"kind":"global"},"change":-0.1}
    ]});
    let created = client
        .post(format!("{base}/api/v1/scenarios"))
        .json(&scenario)
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let duplicate = client
        .post(format!("{base}/api/v1/scenarios"))
        .json(&scenario)
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::CONFLICT);
    let updated: Value = client
        .patch(format!("{base}/api/v1/scenarios/integration-test"))
        .json(&json!({"name":"Updated test"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated["version"], 2);
    let versions: Value = client
        .get(format!("{base}/api/v1/scenarios/integration-test/versions"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(versions.as_array().unwrap().len(), 2);
    let restored: Value = client
        .post(format!(
            "{base}/api/v1/scenarios/integration-test/versions/1/restore"
        ))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(restored["version"], 3);
    assert_eq!(restored["scenario"]["name"], "Integration test");
    assert!(
        client
            .delete(format!("{base}/api/v1/scenarios/integration-test"))
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    assert_eq!(
        client
            .get(format!("{base}/api/v1/scenarios/integration-test"))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    server.abort();
}

#[test]
fn shock_scopes_resolve_in_order_and_reject_duplicates() {
    use stresslab_domain::{Market, MarketId, MarketShock, ShockScope, StressScenario};
    let market = Market {
        id: MarketId::native("BTC").unwrap(),
        venue: "hyperliquid".into(),
        category: Some("major".into()),
        base_asset: None,
        quote_asset: None,
        source_fields: Default::default(),
    };
    let mut scenario = StressScenario {
        id: "test".into(),
        name: "Test".into(),
        description: None,
        shocks: vec![
            MarketShock {
                scope: ShockScope::Global,
                change: -0.1,
            },
            MarketShock {
                scope: ShockScope::Category("major".into()),
                change: -0.2,
            },
            MarketShock {
                scope: ShockScope::Venue("hyperliquid".into()),
                change: -0.3,
            },
            MarketShock {
                scope: ShockScope::Market(MarketId::native("BTC").unwrap()),
                change: -0.4,
            },
        ],
    };
    close(scenario.resolve_shock(&market).unwrap().change, -0.4);
    scenario.shocks.pop();
    close(scenario.resolve_shock(&market).unwrap().change, -0.3);
    scenario.shocks.push(MarketShock {
        scope: ShockScope::Global,
        change: -0.5,
    });
    assert!(scenario.resolve_shock(&market).is_err());
}

#[tokio::test]
async fn reverse_rejects_invalid_equity_and_tiers() {
    for (equity, tiers) in [
        (0, json!([{"up_to":null,"rate":0.1}])),
        (-1, json!([{"up_to":null,"rate":0.1}])),
        (
            100,
            json!([{"up_to":100,"rate":0.2},{"up_to":null,"rate":0.1}]),
        ),
        (100, json!([{"up_to":100,"rate":0.1}])),
    ] {
        let request = serde_json::from_value(json!({
            "equity":equity, "positions":[{"market":"BTC","quantity":1,"reference_price":100}],
            "vector":{"type":"uniform","direction":-1}, "margin_tiers":tiers, "max_shock":0.9
        }))
        .unwrap();
        assert!(stress_lab::reverse(Json(request)).await.is_err());
    }
}
