//! R-SCALE-01: scenario scale. Ranges are stored in km and converted to hexes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::data::GameData;
use crate::error::RuleError;
use crate::math::round_half_up;
use crate::time::TimeSetup;

/// R-SCALE-01, R-TURN-02 (decision 2026-12-01, `company_scale`): what a
/// scenario changes of the operational scale besides the hex size — the turn
/// clock and the ranges. Empty: the rules' defaults, as before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScaleSetup {
    pub time: TimeSetup,
    pub ranges: RangeOverrides,
}

/// R-SCALE-01: `scenario.json` `ranges` — ranges in km that replace those of
/// `rules.json` and `units.json` in this scenario (a company-scale lesson:
/// mortars and batteries 3–5 km, an HQ radius of 1–2 km). Still converted to
/// hexes at load, rounded, at least 1. Only ranges a class already has may be
/// replaced.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RangeOverrides {
    /// `rules.json` `supply.hq_bonus_radius_km` (R-SUP-02).
    #[serde(default)]
    pub hq_bonus_radius_km: Option<f64>,
    /// `rules.json` `hq.attach_radius_km` (R-HQ-01).
    #[serde(default)]
    pub attach_radius_km: Option<f64>,
    /// `rules.json` `air.intercept_radius_km` (R-AIR-02).
    #[serde(default)]
    pub intercept_radius_km: Option<f64>,
    /// `rules.json` `fog.recon_depth_km` (R-MODE-01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recon_depth_km: Option<f64>,
    /// Class id → its ranges (`units.json` fields of the same names).
    #[serde(default)]
    pub units: BTreeMap<String, ClassRanges>,
}

/// R-SCALE-01: the ranges of one unit class in a scenario.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassRanges {
    #[serde(default)]
    pub range_km: Option<f64>,
    #[serde(default)]
    pub radius_km: Option<f64>,
    #[serde(default)]
    pub sam_radius_km: Option<f64>,
    #[serde(default)]
    pub heli_range_km: Option<f64>,
}

impl RangeOverrides {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The game data with these ranges in place.
    pub fn apply(&self, data: &GameData) -> Result<GameData, RuleError> {
        let bad = |what: &str| RuleError::InvalidData(format!("ranges: {what}"));
        let check = |what: &str, km: Option<f64>| match km {
            Some(v) if !(v.is_finite() && v > 0.0) => Err(bad(&format!("{what} must be > 0"))),
            _ => Ok(km),
        };
        let mut out = data.clone();
        let rules = &mut out.rules;
        if let Some(v) = check("hq_bonus_radius_km", self.hq_bonus_radius_km)? {
            rules.supply.hq_bonus_radius_km = v;
        }
        if let Some(v) = check("attach_radius_km", self.attach_radius_km)? {
            rules.hq.attach_radius_km = v;
        }
        if let Some(v) = check("intercept_radius_km", self.intercept_radius_km)? {
            rules.air.intercept_radius_km = v;
        }
        if let Some(v) = check("recon_depth_km", self.recon_depth_km)? {
            rules.fog.recon_depth_km = v;
        }
        for (id, r) in &self.units {
            let class = out.units.get_mut(id)?;
            for (name, new, old) in [
                ("range_km", r.range_km, &mut class.range_km),
                ("radius_km", r.radius_km, &mut class.radius_km),
                ("sam_radius_km", r.sam_radius_km, &mut class.sam_radius_km),
                ("heli_range_km", r.heli_range_km, &mut class.heli_range_km),
            ] {
                if let Some(v) = check(&format!("{id}.{name}"), new)? {
                    if old.is_none() {
                        return Err(bad(&format!("`{id}` has no {name} to replace")));
                    }
                    *old = Some(v);
                }
            }
        }
        Ok(out)
    }
}

/// R-SCALE-01: km → hexes, rounded half up, at least 1.
pub fn range_in_hexes(km: f64, hex_km: f64) -> u32 {
    let hexes = round_half_up(km / hex_km);
    hexes.max(1) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_scale_01_ranges_table() {
        // artillery, mobile SAM, static SAM, interception, heli transfer, aviation
        for (km, at10, at5) in [
            (20.0, 2, 4),
            (20.0, 2, 4),
            (30.0, 3, 6),
            (100.0, 10, 20),
            (80.0, 8, 16),
            (250.0, 25, 50),
        ] {
            assert_eq!(range_in_hexes(km, 10.0), at10);
            assert_eq!(range_in_hexes(km, 5.0), at5);
        }
    }

    #[test]
    fn r_scale_01_minimum_one_hex() {
        assert_eq!(range_in_hexes(2.0, 10.0), 1);
    }
}
