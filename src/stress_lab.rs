use axum::{Json, http::StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type ApiError = (StatusCode, String);

fn invalid(message: impl Into<String>) -> ApiError {
    (StatusCode::UNPROCESSABLE_ENTITY, message.into())
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Long,
    Short,
}

impl Side {
    fn sign(self) -> f64 {
        match self {
            Self::Long => 1.0,
            Self::Short => -1.0,
        }
    }
}

#[derive(Deserialize)]
pub struct SensitivityRequest {
    pub equity: f64,
    pub gross_exposure: f64,
    pub net_exposure: f64,
    pub isolated_collateral: f64,
    pub isolated_side: Side,
    pub collateral_multipliers: Vec<f64>,
    pub size_multipliers: Vec<f64>,
    pub leverage_levels: Vec<f64>,
    pub shocks: Vec<f64>,
}

#[derive(Serialize)]
pub struct Cell {
    pub shock: f64,
    pub pnl: f64,
    pub stressed_equity: f64,
}

#[derive(Serialize)]
pub struct Row {
    pub level: f64,
    pub baseline_equity: f64,
    pub gross_exposure: f64,
    pub gross_leverage: f64,
    pub zero_equity_shock: Option<f64>,
    pub cells: Vec<Cell>,
}

#[derive(Serialize)]
pub struct SensitivityResult {
    pub collateral: Vec<Row>,
    pub position_size: Vec<Row>,
    pub isolated_leverage: Vec<Row>,
    pub assumptions: Vec<&'static str>,
}

fn validate_axis(values: &[f64], name: &str, valid: impl Fn(f64) -> bool) -> Result<(), ApiError> {
    if values.is_empty()
        || values.len() > 50
        || values.iter().any(|&v| !v.is_finite() || !valid(v))
        || values.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(invalid(format!(
            "{name} must contain 1 to 50 strictly increasing valid values."
        )));
    }
    Ok(())
}

fn row(level: f64, equity: f64, gross: f64, signed: f64, shocks: &[f64]) -> Result<Row, ApiError> {
    if !positive(equity) || !positive(gross) || !signed.is_finite() || !(gross / equity).is_finite()
    {
        return Err(invalid(
            "Sensitivity inputs exceed the supported numeric range.",
        ));
    }
    let cells: Vec<_> = shocks
        .iter()
        .map(|&shock| Cell {
            shock,
            pnl: signed * shock,
            stressed_equity: equity + signed * shock,
        })
        .collect();
    if cells
        .iter()
        .any(|c| !c.pnl.is_finite() || !c.stressed_equity.is_finite())
    {
        return Err(invalid("Sensitivity calculations overflow."));
    }
    let zero = if signed != 0.0 {
        Some(-equity / signed).filter(|v| v.is_finite())
    } else {
        None
    };
    Ok(Row {
        level,
        baseline_equity: equity,
        gross_exposure: gross,
        gross_leverage: gross / equity,
        zero_equity_shock: zero,
        cells,
    })
}

pub async fn sensitivity(
    Json(req): Json<SensitivityRequest>,
) -> Result<Json<SensitivityResult>, ApiError> {
    if !positive(req.equity)
        || !positive(req.gross_exposure)
        || !positive(req.isolated_collateral)
        || !req.net_exposure.is_finite()
        || req.net_exposure.abs() > req.gross_exposure
    {
        return Err(invalid(
            "Equity, gross exposure and isolated collateral must be positive, and absolute net exposure cannot exceed gross exposure.",
        ));
    }
    validate_axis(&req.collateral_multipliers, "Collateral multipliers", |v| {
        v > 0.0
    })?;
    validate_axis(&req.size_multipliers, "Size multipliers", |v| v > 0.0)?;
    validate_axis(&req.leverage_levels, "Leverage levels", |v| v > 0.0)?;
    validate_axis(&req.shocks, "Shocks", |v| v > -1.0 && v <= 10.0)?;
    let collateral = req
        .collateral_multipliers
        .iter()
        .map(|&v| {
            row(
                v,
                req.equity * v,
                req.gross_exposure,
                req.net_exposure,
                &req.shocks,
            )
        })
        .collect::<Result<_, _>>()?;
    let position_size = req
        .size_multipliers
        .iter()
        .map(|&v| {
            row(
                v,
                req.equity,
                req.gross_exposure * v,
                req.net_exposure * v,
                &req.shocks,
            )
        })
        .collect::<Result<_, _>>()?;
    let isolated_leverage = req
        .leverage_levels
        .iter()
        .map(|&v| {
            let exposure = req.isolated_collateral * v;
            row(
                v,
                req.isolated_collateral,
                exposure,
                exposure * req.isolated_side.sign(),
                &req.shocks,
            )
        })
        .collect::<Result<_, _>>()?;
    Ok(Json(SensitivityResult {
        collateral,
        position_size,
        isolated_leverage,
        assumptions: vec![
            "Uniform instantaneous price shocks; positions remain fixed within each experiment.",
            "Collateral changes keep exposure fixed. Size changes keep equity fixed. Isolated leverage uses the supplied collateral and side.",
            "Zero equity is a hypothetical boundary, not a liquidation price. Fees, funding and margin enforcement are excluded.",
        ],
    }))
}

#[derive(Deserialize)]
pub struct StressPosition {
    pub market: String,
    pub quantity: f64,
    pub reference_price: f64,
    pub category: Option<String>,
}

#[derive(Deserialize)]
pub struct MarginTier {
    /// Cumulative gross exposure cap. The final tier must have no cap.
    pub up_to: Option<f64>,
    pub rate: f64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Vector {
    Uniform { direction: f64 },
    SingleMarket { market: String, direction: f64 },
    Category { category: String, direction: f64 },
    Directional { adverse: bool },
}

#[derive(Deserialize)]
pub struct ReverseRequest {
    pub equity: f64,
    pub positions: Vec<StressPosition>,
    pub vector: Vector,
    pub margin_tiers: Vec<MarginTier>,
    pub max_shock: f64,
}

#[derive(Serialize)]
pub struct Target {
    pub target: &'static str,
    pub status: &'static str,
    pub shock: Option<f64>,
    pub equity: Option<f64>,
    pub margin_buffer: Option<f64>,
    pub method: &'static str,
}

#[derive(Serialize)]
pub struct ReverseResult {
    pub effective_max_shock: f64,
    pub pnl_per_unit_shock: f64,
    pub baseline_margin: f64,
    pub gross_change_per_unit_shock: f64,
    pub market_weights: BTreeMap<String, f64>,
    pub margin_buffer_non_monotonic: bool,
    pub targets: Vec<Target>,
    pub assumptions: Vec<&'static str>,
}

fn margin(gross: f64, tiers: &[MarginTier]) -> f64 {
    let mut lower = 0.0;
    let mut total = 0.0;
    for tier in tiers {
        let upper = tier.up_to.unwrap_or(gross).min(gross);
        total += (upper - lower).max(0.0) * tier.rate;
        if upper >= gross {
            break;
        }
        lower = upper;
    }
    total
}

fn direction(value: f64) -> Result<f64, ApiError> {
    if value == -1.0 || value == 1.0 {
        Ok(value)
    } else {
        Err(invalid("Direction must be -1 or 1."))
    }
}

pub async fn reverse(Json(req): Json<ReverseRequest>) -> Result<Json<ReverseResult>, ApiError> {
    if !positive(req.equity)
        || !positive(req.max_shock)
        || req.max_shock > 10.0
        || req.positions.is_empty()
        || req.positions.len() > 5000
    {
        return Err(invalid(
            "Provide positive equity, a maximum shock up to 10, and 1 to 5,000 positions.",
        ));
    }
    if req.margin_tiers.is_empty()
        || req.margin_tiers.len() > 50
        || req.margin_tiers.last().is_none_or(|t| t.up_to.is_some())
    {
        return Err(invalid(
            "Provide up to 50 margin tiers ending with an uncapped tier.",
        ));
    }
    let mut cap = 0.0;
    let mut rate = 0.0;
    for (i, tier) in req.margin_tiers.iter().enumerate() {
        if !tier.rate.is_finite()
            || tier.rate < rate
            || tier.rate > 1.0
            || tier.up_to.is_some_and(|v| !v.is_finite() || v <= cap)
            || (tier.up_to.is_none() && i + 1 != req.margin_tiers.len())
        {
            return Err(invalid(
                "Margin caps must increase and rates must be nondecreasing between 0 and 1.",
            ));
        }
        if let Some(v) = tier.up_to {
            cap = v;
        }
        rate = tier.rate;
    }
    let mut net = BTreeMap::<String, f64>::new();
    let mut categories = BTreeMap::<String, Option<String>>::new();
    let mut gross_by_market = BTreeMap::<String, f64>::new();
    for p in &req.positions {
        if p.market.trim().is_empty()
            || p.market.len() > 100
            || !p.quantity.is_finite()
            || !positive(p.reference_price)
        {
            return Err(invalid(
                "Positions require a market, finite quantity and positive reference price.",
            ));
        }
        let exposure = p.quantity * p.reference_price;
        if !exposure.is_finite() {
            return Err(invalid("Position exposure overflow."));
        }
        *net.entry(p.market.clone()).or_default() += exposure;
        *gross_by_market.entry(p.market.clone()).or_default() += exposure.abs();
        if let Some(prior) = categories.insert(p.market.clone(), p.category.clone())
            && prior != p.category
        {
            return Err(invalid("Each market must have a consistent category."));
        }
    }
    let mut weights = BTreeMap::new();
    for (market, exposure) in &net {
        let weight = match &req.vector {
            Vector::Uniform { direction: d } => direction(*d)?,
            Vector::SingleMarket {
                market: target,
                direction: d,
            } => {
                if market == target {
                    direction(*d)?
                } else {
                    0.0
                }
            }
            Vector::Category {
                category,
                direction: d,
            } => {
                if categories[market].as_ref() == Some(category) {
                    direction(*d)?
                } else {
                    0.0
                }
            }
            Vector::Directional { adverse } => {
                if *adverse {
                    -exposure.signum()
                } else {
                    exposure.signum()
                }
            }
        };
        weights.insert(
            market.clone(),
            if *exposure == 0.0 && matches!(req.vector, Vector::Directional { .. }) {
                0.0
            } else {
                weight
            },
        );
    }
    // Validate selectors even when no market matches.
    match &req.vector {
        Vector::SingleMarket {
            market,
            direction: d,
        } => {
            direction(*d)?;
            if !net.contains_key(market) {
                return Err(invalid("Selected market is absent."));
            }
        }
        Vector::Category {
            category,
            direction: d,
        } => {
            direction(*d)?;
            if category.is_empty() || !categories.values().any(|c| c.as_ref() == Some(category)) {
                return Err(invalid("Selected category is absent."));
            }
        }
        Vector::Uniform { direction: d } => {
            direction(*d)?;
        }
        Vector::Directional { .. } => {}
    }
    let gross: f64 = gross_by_market.values().sum();
    let pnl_slope: f64 = net.iter().map(|(m, n)| n * weights[m]).sum();
    let gross_slope: f64 = gross_by_market.iter().map(|(m, n)| n * weights[m]).sum();
    if !gross.is_finite() || !pnl_slope.is_finite() || !gross_slope.is_finite() {
        return Err(invalid("Portfolio exposure overflow."));
    }
    let mut bound = req.max_shock;
    for weight in weights.values() {
        if *weight < 0.0 {
            bound = bound.min(0.999999 / -weight);
        }
        if *weight > 0.0 {
            bound = bound.min(10.0 / weight);
        }
    }
    let equity_at = |t: f64| req.equity + pnl_slope * t;
    let buffer_at =
        |t: f64| equity_at(t) - margin((gross + gross_slope * t).max(0.0), &req.margin_tiers);
    if !equity_at(bound).is_finite()
        || !(gross + gross_slope * bound).is_finite()
        || !buffer_at(bound).is_finite()
    {
        return Err(invalid("Stress calculations overflow."));
    }
    let baseline_margin = margin(gross, &req.margin_tiers);
    let mut points = vec![0.0, bound];
    if gross_slope != 0.0 {
        for tier in &req.margin_tiers {
            if let Some(cap) = tier.up_to {
                let t = (cap - gross) / gross_slope;
                if t > 0.0 && t < bound {
                    points.push(t);
                }
            }
        }
    }
    points.sort_by(f64::total_cmp);
    let slopes: Vec<_> = points
        .windows(2)
        .map(|w| buffer_at(w[1]) - buffer_at(w[0]))
        .collect();
    let non_monotonic = slopes.iter().any(|s| *s > 0.0) && slopes.iter().any(|s| *s < 0.0);
    let mut targets = Vec::new();
    for (name, loss) in [
        ("10% equity loss", 0.1),
        ("25% equity loss", 0.25),
        ("50% equity loss", 0.5),
        ("Zero equity", 1.0),
    ] {
        let shock = if pnl_slope < 0.0 {
            let t = req.equity * loss / -pnl_slope;
            (t <= bound).then_some(t)
        } else {
            None
        };
        targets.push(Target {
            target: name,
            status: if shock.is_some() {
                "reached"
            } else {
                "unreachable_within_bound"
            },
            shock,
            equity: shock.map(equity_at),
            margin_buffer: shock.map(buffer_at),
            method: "analytical",
        });
    }
    let mut crossing = if buffer_at(0.0) <= 0.0 {
        Some(0.0)
    } else {
        None
    };
    if crossing.is_none() {
        for interval in points.windows(2) {
            let (mut lo, mut hi) = (interval[0], interval[1]);
            if buffer_at(hi) <= 0.0 {
                // Tier boundaries partition the path into linear segments. Find the first crossing.
                for _ in 0..80 {
                    let mid = lo + (hi - lo) / 2.0;
                    if buffer_at(mid) > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                crossing = Some(hi);
                break;
            }
        }
    }
    targets.push(Target {
        target: "Margin buffer exhaustion",
        status: match crossing {
            Some(0.0) => "already_exhausted",
            Some(_) => "reached",
            None => "unreachable_within_bound",
        },
        shock: crossing,
        equity: crossing.map(equity_at),
        margin_buffer: crossing.map(buffer_at),
        method: "bounded_bisection",
    });
    Ok(Json(ReverseResult {
        effective_max_shock: bound,
        pnl_per_unit_shock: pnl_slope,
        baseline_margin,
        gross_change_per_unit_shock: gross_slope,
        market_weights: weights,
        margin_buffer_non_monotonic: non_monotonic,
        targets,
        assumptions: vec![
            "Shock magnitude scales the selected market directions. Prices remain positive.",
            "Margin is a hypothetical progressive charge on gross exposure using the supplied tiers.",
            "The buffer is equity minus margin. No funding, fees, execution or exchange margin rules are modeled.",
            "Targets describe the first crossing inside the stated bound; hedged portfolios may have no loss target.",
        ],
    }))
}
