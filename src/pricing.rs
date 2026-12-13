//! Snapshot reference-price resolution with explicit source provenance.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct PriceResolutionRequest {
    /// Snapshot time as Unix milliseconds in UTC.
    pub snapshot_timestamp_ms: i64,
    #[serde(default)]
    pub verified_snapshot_mark_price: Option<f64>,
    #[serde(default)]
    pub position_notional: Option<f64>,
    #[serde(default)]
    pub absolute_quantity: Option<f64>,
    #[serde(default)]
    pub candles: Vec<CandleClose>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CandleClose {
    /// Time at which this one-minute candle is fully complete, Unix ms UTC.
    pub close_timestamp_ms: i64,
    pub close: f64,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PriceSource {
    SnapshotMark,
    PositionNotional,
    CompletedCandle,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PriceStatus {
    Observed,
    Inferred,
    Proxied,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PriceResolution {
    pub price: Option<f64>,
    pub source: PriceSource,
    pub observation_timestamp_ms: Option<i64>,
    pub staleness_seconds: Option<f64>,
    pub status: PriceStatus,
}

fn valid_price(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// Resolve in snapshot-mark, notional/quantity, completed-candle order.
/// Entry prices are deliberately absent from this input and can never be used.
pub fn resolve_reference_price(request: PriceResolutionRequest) -> PriceResolution {
    let snapshot_time = request.snapshot_timestamp_ms;
    if snapshot_time < 0 {
        return unavailable();
    }
    if let Some(price) = request
        .verified_snapshot_mark_price
        .filter(|p| valid_price(*p))
    {
        return result(
            price,
            PriceSource::SnapshotMark,
            Some(snapshot_time),
            snapshot_time,
            PriceStatus::Observed,
        );
    }
    if let (Some(notional), Some(quantity)) = (request.position_notional, request.absolute_quantity)
    {
        if notional.is_finite() && notional != 0.0 && quantity.is_finite() && quantity > 0.0 {
            let price = notional.abs() / quantity;
            if valid_price(price) {
                return result(
                    price,
                    PriceSource::PositionNotional,
                    Some(snapshot_time),
                    snapshot_time,
                    PriceStatus::Inferred,
                );
            }
        }
    }
    let candle = request
        .candles
        .into_iter()
        .filter(|c| {
            c.close_timestamp_ms >= 0
                && c.close_timestamp_ms <= snapshot_time
                && valid_price(c.close)
        })
        .max_by_key(|c| c.close_timestamp_ms);
    if let Some(candle) = candle {
        return result(
            candle.close,
            PriceSource::CompletedCandle,
            Some(candle.close_timestamp_ms),
            snapshot_time,
            PriceStatus::Proxied,
        );
    }
    unavailable()
}

fn result(
    price: f64,
    source: PriceSource,
    timestamp: Option<i64>,
    snapshot_time: i64,
    status: PriceStatus,
) -> PriceResolution {
    PriceResolution {
        price: Some(price),
        source,
        observation_timestamp_ms: timestamp,
        staleness_seconds: timestamp.map(|t| (snapshot_time - t) as f64 / 1_000.0),
        status,
    }
}

fn unavailable() -> PriceResolution {
    PriceResolution {
        price: None,
        source: PriceSource::Unavailable,
        observation_timestamp_ms: None,
        staleness_seconds: None,
        status: PriceStatus::Unavailable,
    }
}
