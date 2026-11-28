//! R-TUT-04: how likely a staged fight shows its outcome, from the same
//! forecast the player sees (R-COMBAT-03, binomial).

use ceasefire_core::game::{GameState, UnitId};
use ceasefire_core::prob::hits_distribution;
use ceasefire_core::RuleError;

/// Probability that `target` leaves its hex after `unit`'s attack now —
/// destroyed, or forced to retreat (R-COMBAT-06: strength left ≤
/// `retreat.max_strength`, or heavy losses at low readiness). A retreat
/// that finds no free hex is not checked here (the lesson map is staged
/// so that one exists); `fortified_hold` strongholds never vacate.
pub fn vacate_chance(s: &GameState, unit: UnitId, target: UnitId) -> Result<f64, RuleError> {
    let f = s.forecast_attack(unit, target)?;
    let d = s.unit(target).ok_or(RuleError::UnknownUnit(target.0))?;
    // The defender's readiness as it fights (shooter of the return fire).
    let [_, back] = s.explain_attack(unit, target)?;
    let r = &s.data().rules.retreat;
    let holds = s.variants().fortified_hold
        && s.data()
            .terrain
            .get(
                &s.map()
                    .cell(d.hex)
                    .map(|c| c.terrain.clone())
                    .unwrap_or_default(),
            )
            .is_ok_and(|t| t.def.stronghold);
    let v = f.exchange.vs_defender;
    let dist = hits_distribution(&[(v.n, v.p)], u32::from(d.strength));
    Ok(dist
        .iter()
        .enumerate()
        .filter(|(k, _)| {
            let left = u32::from(d.strength).saturating_sub(*k as u32);
            left == 0
                || (!holds
                    && (left <= u32::from(r.max_strength)
                        || (*k as u32 >= u32::from(r.heavy_loss_steps)
                            && back.readiness_pct < r.low_readiness_pct)))
        })
        .map(|(_, p)| p)
        .sum())
}
