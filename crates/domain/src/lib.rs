//! Strongly typed, storage-independent models for portfolio risk analysis.
//!
//! Timestamps are UTC Unix milliseconds. Raw source fields are retained in
//! `source_fields` wherever normalized source records are represented.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub type SourceFields = BTreeMap<String, Value>;

/// UTC instant represented as Unix milliseconds, avoiding local-time ambiguity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UtcTimestamp(pub i64);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MarketId {
    Native { coin: String },
    Hip3 { dex: String, coin: String },
}

impl MarketId {
    pub fn native(coin: impl AsRef<str>) -> Result<Self, DomainError> {
        let coin = canonical_component(coin.as_ref(), true, "coin")?;
        Ok(Self::Native { coin })
    }

    pub fn hip3(dex: impl AsRef<str>, coin: impl AsRef<str>) -> Result<Self, DomainError> {
        let dex = canonical_component(dex.as_ref(), false, "dex")?;
        let coin = canonical_component(coin.as_ref(), true, "coin")?;
        Ok(Self::Hip3 { dex, coin })
    }

    pub fn coin(&self) -> &str {
        match self {
            Self::Native { coin } | Self::Hip3 { coin, .. } => coin,
        }
    }
}

fn canonical_component(
    value: &str,
    uppercase: bool,
    name: &'static str,
) -> Result<String, DomainError> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(DomainError::InvalidIdentifier(name));
    }
    Ok(if uppercase {
        value.to_ascii_uppercase()
    } else {
        value.to_ascii_lowercase()
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    InvalidIdentifier(&'static str),
    InvalidShock,
    InvalidPositionValues,
    DuplicateShockScope,
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidIdentifier(name) => write!(f, "invalid {name} identifier"),
            Self::InvalidShock => write!(
                f,
                "shock must be finite, greater than -100%, and at most +1,000%"
            ),
            Self::InvalidPositionValues => write!(
                f,
                "position quantity and reference price must be finite, with a positive reference price"
            ),
            Self::DuplicateShockScope => write!(f, "scenario contains duplicate shock scopes"),
        }
    }
}

impl std::error::Error for DomainError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetManifest {
    pub dataset_id: String,
    pub revision: String,
    pub discovered_at: UtcTimestamp,
    pub source_url: String,
    pub files: Vec<DatasetFile>,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetFile {
    pub path: String,
    pub sha256: Option<String>,
    pub byte_length: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub observed_at: UtcTimestamp,
    pub dataset_revision: String,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub venue: String,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSnapshot {
    pub snapshot_id: String,
    pub account_id: String,
    pub collateral_scope: CollateralScope,
    pub margin_mode: MarginMode,
    pub account_value: Option<f64>,
    pub total_margin_used: Option<f64>,
    pub is_unified: Option<bool>,
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Market {
    pub id: MarketId,
    pub venue: String,
    pub category: Option<String>,
    pub base_asset: Option<String>,
    pub quote_asset: Option<String>,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionSnapshot {
    pub snapshot_id: String,
    pub account_id: String,
    pub market_id: MarketId,
    pub collateral_scope: CollateralScope,
    pub signed_quantity: f64,
    pub entry_price: Option<f64>,
    pub notional: Option<f64>,
    pub margin_mode: MarginMode,
    pub configured_leverage: Option<f64>,
    pub liquidation_price: Option<f64>,
    pub observed_at: UtcTimestamp,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarginMode {
    Cross,
    Isolated,
    Portfolio,
    Unified,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarginTier {
    pub asset: String,
    pub maximum_position_value: f64,
    pub maintenance_margin_rate: f64,
    pub maximum_leverage: f64,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CollateralScope {
    Unified {
        account_id: String,
    },
    Cross {
        account_id: String,
        venue: String,
        collateral: String,
    },
    Isolated {
        account_id: String,
        market_id: MarketId,
    },
    Portfolio {
        account_id: String,
        venue: String,
    },
    Unverified {
        account_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferencePrice {
    pub price: Option<f64>,
    pub source: ReferencePriceSource,
    pub observed_at: Option<UtcTimestamp>,
    pub staleness_seconds: Option<f64>,
    pub is_verified: bool,
    pub quality_flags: Vec<DataQualityWarning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferencePriceSource {
    SnapshotMark,
    PositionNotional,
    CandleClose,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketCandle {
    pub market_id: MarketId,
    pub opened_at: UtcTimestamp,
    pub closed_at: UtcTimestamp,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    #[serde(default)]
    pub source_fields: SourceFields,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Portfolio {
    pub id: String,
    pub snapshot_id: String,
    pub account_id: String,
    pub collateral_scope: CollateralScope,
    pub positions: Vec<PositionSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressScenario {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub shocks: Vec<MarketShock>,
}

impl StressScenario {
    /// Resolve a market shock using deterministic Market > Venue > Category > Global precedence.
    pub fn resolve_shock(&self, market: &Market) -> Result<ResolvedShock, DomainError> {
        let mut seen = std::collections::BTreeSet::new();
        for shock in &self.shocks {
            if !shock.change.is_finite() || shock.change <= -1.0 || shock.change > 10.0 {
                return Err(DomainError::InvalidShock);
            }
            if !seen.insert(shock.scope.canonical_key()) {
                return Err(DomainError::DuplicateShockScope);
            }
        }
        Ok(self
            .shocks
            .iter()
            .filter(|shock| shock.scope.matches(market))
            .max_by_key(|shock| shock.scope.precedence())
            .map(|shock| ResolvedShock {
                change: shock.change,
                source: Some(shock.scope.clone()),
            })
            .unwrap_or(ResolvedShock {
                change: 0.0,
                source: None,
            }))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketShock {
    pub scope: ShockScope,
    /// Decimal return: -0.1 means -10%.
    pub change: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ShockScope {
    Global,
    Category(String),
    Venue(String),
    Market(MarketId),
}

impl ShockScope {
    fn canonical_key(&self) -> String {
        match self {
            Self::Global => "global".to_owned(),
            Self::Category(value) => format!("category:{}", value.to_ascii_lowercase()),
            Self::Venue(value) => format!("venue:{}", value.to_ascii_lowercase()),
            Self::Market(MarketId::Native { coin }) => {
                format!("market:native:{}", coin.to_ascii_uppercase())
            }
            Self::Market(MarketId::Hip3 { dex, coin }) => format!(
                "market:hip3:{}:{}",
                dex.to_ascii_lowercase(),
                coin.to_ascii_uppercase()
            ),
        }
    }

    fn precedence(&self) -> u8 {
        match self {
            Self::Global => 0,
            Self::Category(_) => 1,
            Self::Venue(_) => 2,
            Self::Market(_) => 3,
        }
    }

    fn matches(&self, market: &Market) -> bool {
        match self {
            Self::Global => true,
            Self::Category(category) => market
                .category
                .as_ref()
                .is_some_and(|v| v.eq_ignore_ascii_case(category)),
            Self::Venue(venue) => market.venue.eq_ignore_ascii_case(venue),
            Self::Market(id) => {
                ShockScope::Market(id.clone()).canonical_key()
                    == ShockScope::Market(market.id.clone()).canonical_key()
            }
        }
    }
}

/// Deterministic linear mark-to-market PnL for a signed position quantity.
/// `shock` is a decimal return, so `-0.1` represents a 10% decline.
pub fn linear_pnl_change(
    signed_quantity: f64,
    reference_price: f64,
    shock: f64,
) -> Result<f64, DomainError> {
    if !signed_quantity.is_finite() || !reference_price.is_finite() || reference_price <= 0.0 {
        return Err(DomainError::InvalidPositionValues);
    }
    if !shock.is_finite() || shock <= -1.0 || shock > 10.0 {
        return Err(DomainError::InvalidShock);
    }
    Ok(signed_quantity * (reference_price * (1.0 + shock) - reference_price))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedShock {
    pub change: f64,
    /// None means no configured rule matched and the default zero shock applies.
    pub source: Option<ShockScope>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationRun {
    pub id: String,
    pub portfolio_id: String,
    pub scenario: StressScenario,
    pub executed_at: UtcTimestamp,
    pub dataset_revision: String,
    pub position_results: Vec<PositionStressResult>,
    pub account_result: AccountStressResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionStressResult {
    pub market_id: MarketId,
    pub signed_quantity: f64,
    pub baseline_price: Option<f64>,
    pub stressed_price: Option<f64>,
    pub shock: f64,
    pub pnl_change: Option<f64>,
    pub risk_contributions: Vec<RiskContribution>,
    pub liquidation_estimate: Option<LiquidationEstimate>,
    pub quality_flags: Vec<DataQualityWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountStressResult {
    pub collateral_scope: CollateralScope,
    pub baseline_equity: Option<f64>,
    pub stressed_equity: Option<f64>,
    pub pnl_change: Option<f64>,
    pub gross_exposure: f64,
    pub net_exposure: f64,
    pub equity_is_verified: bool,
    pub quality_flags: Vec<DataQualityWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskContribution {
    pub component: String,
    pub amount: f64,
    pub share_of_total: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidationEstimate {
    pub estimated_price: Option<f64>,
    pub distance_fraction: Option<f64>,
    pub method: String,
    pub assumptions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoricalReplay {
    pub id: String,
    pub portfolio_id: String,
    pub start: UtcTimestamp,
    pub end: UtcTimestamp,
    pub interval_ms: u64,
    pub observations: Vec<ReplayObservation>,
    pub market_coverage: BTreeMap<MarketId, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayObservation {
    pub observed_at: UtcTimestamp,
    pub equity: Option<f64>,
    pub pnl_change: Option<f64>,
    pub missing_markets: Vec<MarketId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum DataQualityWarning {
    UnverifiedCollateralScope,
    MissingReferencePrice,
    InferredReferencePrice,
    StaleReferencePrice,
    MissingMarketData,
    InvalidSourceValue(String),
    SchemaDrift(String),
}
