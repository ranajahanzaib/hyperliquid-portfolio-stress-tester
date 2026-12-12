//! Mode A: snapshot liquidation-threshold comparison.
//!
//! These helpers compare prices to the liquidation price reported in a position
//! snapshot. A snapshot liquidation price is not necessarily valid once other
//! positions or collateral values change, and a crossing is a threshold
//! comparison, not evidence of an executed liquidation.

pub const MODE_A_LABEL: &str = "Snapshot liquidation-threshold comparison";

/// Directional distance from the reference price to the reported liquidation
/// price, as a fraction of the reference price.
///
/// Long: `(reference - liquidation) / reference`.
/// Short: `(liquidation - reference) / reference`.
///
/// Negative values are preserved: they indicate a reference price that is
/// already beyond the threshold, or inconsistent inputs. Returns `None` for
/// non-finite or non-positive prices, or a zero size.
pub fn directional_distance(size: f64, reference: f64, liquidation: f64) -> Option<f64> {
    if !size.is_finite()
        || size == 0.0
        || !reference.is_finite()
        || reference <= 0.0
        || !liquidation.is_finite()
        || liquidation <= 0.0
    {
        return None;
    }
    Some(if size > 0.0 {
        (reference - liquidation) / reference
    } else {
        (liquidation - reference) / reference
    })
}

/// Whether a (possibly shocked) price has reached the reported threshold.
///
/// Long: crossed when `price <= liquidation`.
/// Short: crossed when `price >= liquidation`.
pub fn threshold_crossed(size: f64, price: f64, liquidation: f64) -> Option<bool> {
    if !size.is_finite()
        || size == 0.0
        || !price.is_finite()
        || price <= 0.0
        || !liquidation.is_finite()
        || liquidation <= 0.0
    {
        return None;
    }
    Some(if size > 0.0 {
        price <= liquidation
    } else {
        price >= liquidation
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_distance_is_positive_above_threshold() {
        let d = directional_distance(1.0, 100.0, 80.0).unwrap();
        assert!((d - 0.2).abs() < 1e-12);
    }

    #[test]
    fn short_distance_is_positive_below_threshold() {
        let d = directional_distance(-1.0, 100.0, 125.0).unwrap();
        assert!((d - 0.25).abs() < 1e-12);
    }

    #[test]
    fn already_crossed_distances_stay_negative() {
        assert!(directional_distance(1.0, 70.0, 80.0).unwrap() < 0.0);
        assert!(directional_distance(-1.0, 130.0, 125.0).unwrap() < 0.0);
    }

    #[test]
    fn invalid_inputs_are_unavailable() {
        assert!(directional_distance(0.0, 100.0, 80.0).is_none());
        assert!(directional_distance(1.0, 0.0, 80.0).is_none());
        assert!(directional_distance(1.0, 100.0, f64::NAN).is_none());
        assert!(threshold_crossed(1.0, -1.0, 80.0).is_none());
    }

    #[test]
    fn long_crossing_is_at_or_below() {
        assert_eq!(threshold_crossed(2.0, 80.0, 80.0), Some(true));
        assert_eq!(threshold_crossed(2.0, 79.0, 80.0), Some(true));
        assert_eq!(threshold_crossed(2.0, 81.0, 80.0), Some(false));
    }

    #[test]
    fn short_crossing_is_at_or_above() {
        assert_eq!(threshold_crossed(-2.0, 125.0, 125.0), Some(true));
        assert_eq!(threshold_crossed(-2.0, 130.0, 125.0), Some(true));
        assert_eq!(threshold_crossed(-2.0, 120.0, 125.0), Some(false));
    }
}
