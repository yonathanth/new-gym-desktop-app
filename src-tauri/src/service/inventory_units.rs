//! Packs, units and what a quantity costs.
//!
//! Everything is stored as a whole number of base units (bottles, not packs). Packs
//! exist only at the edges: typed in by staff, shown back to them, and priced.

/// Packs plus loose units, as base units. An item without packaging takes units only.
pub fn to_base(packs: i64, units: i64, units_per_pack: Option<i64>) -> Result<i64, String> {
    if packs < 0 || units < 0 {
        return Err("Quantities cannot be negative".into());
    }
    match units_per_pack {
        Some(upp) if upp >= 2 => packs
            .checked_mul(upp)
            .and_then(|p| p.checked_add(units))
            .ok_or_else(|| "Quantity is too large".to_string()),
        _ if packs > 0 => Err("This item is not sold in packs; enter units only".into()),
        _ => Ok(units),
    }
}

/// Base units as whole packs and the units left over.
pub fn split(base: i64, units_per_pack: Option<i64>) -> (i64, i64) {
    match units_per_pack {
        Some(upp) if upp >= 2 => (base / upp, base % upp),
        _ => (0, base),
    }
}

pub fn round_money(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// What a sold quantity comes to: every whole pack at the pack price (when there is
/// one) and the rest at the unit price. Deterministic, so a report previewed at the
/// desk is the amount booked.
pub fn price_of(qty: i64, units_per_pack: Option<i64>, unit_price: f64, pack_price: Option<f64>) -> f64 {
    let total = match (units_per_pack, pack_price) {
        (Some(upp), Some(pp)) if upp >= 2 => {
            let (packs, units) = split(qty, Some(upp));
            packs as f64 * pp + units as f64 * unit_price
        }
        _ => qty as f64 * unit_price,
    };
    round_money(total)
}

/// "3 packs + 1 bottle", or "7 bottles" for an item without packaging.
pub fn describe(base: i64, unit_name: &str, pack_name: Option<&str>, units_per_pack: Option<i64>) -> String {
    let plural = |n: i64, word: &str| if n == 1 { word.to_string() } else { format!("{}s", word) };
    match (pack_name, units_per_pack) {
        (Some(pack), Some(upp)) if upp >= 2 && base >= upp => {
            let (p, u) = split(base, Some(upp));
            if u == 0 {
                format!("{} {}", p, plural(p, pack))
            } else {
                format!("{} {} + {} {}", p, plural(p, pack), u, plural(u, unit_name))
            }
        }
        _ => format!("{} {}", base, plural(base, unit_name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_and_units_add_up_to_base_units() {
        assert_eq!(to_base(3, 1, Some(4)), Ok(13));
        assert_eq!(to_base(0, 9, Some(4)), Ok(9), "loose units may exceed a pack");
        assert_eq!(to_base(0, 5, None), Ok(5));
        assert!(to_base(1, 0, None).is_err(), "no packs on an item without packaging");
        assert!(to_base(-1, 0, Some(4)).is_err());
    }

    #[test]
    fn base_units_split_back_into_packs() {
        assert_eq!(split(13, Some(4)), (3, 1));
        assert_eq!(split(13, None), (0, 13));
        for base in 0..50 {
            let (p, u) = split(base, Some(6));
            assert_eq!(to_base(p, u, Some(6)), Ok(base));
        }
    }

    #[test]
    fn whole_packs_sell_at_the_pack_price() {
        // 4 bottles = 90, a bottle = 25: 6 bottles is one pack and two loose.
        assert_eq!(price_of(6, Some(4), 25.0, Some(90.0)), 140.0);
        assert_eq!(price_of(6, Some(4), 25.0, None), 150.0);
        assert_eq!(price_of(3, None, 12.5, None), 37.5);
        assert_eq!(price_of(0, Some(4), 25.0, Some(90.0)), 0.0);
    }

    #[test]
    fn quantities_read_naturally() {
        assert_eq!(describe(13, "bottle", Some("pack"), Some(4)), "3 packs + 1 bottle");
        assert_eq!(describe(8, "bottle", Some("pack"), Some(4)), "2 packs");
        assert_eq!(describe(3, "bottle", Some("pack"), Some(4)), "3 bottles");
        assert_eq!(describe(1, "unit", None, None), "1 unit");
    }
}
