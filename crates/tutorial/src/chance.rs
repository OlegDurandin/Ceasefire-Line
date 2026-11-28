//! R-TUT-04: how likely a staged fight shows its outcome, from the same
//! forecast the player sees (R-COMBAT-03, binomial).

use ceasefire_core::combat::fire_params;
use ceasefire_core::game::{GameState, UnitId};
use ceasefire_core::prob::hits_distribution;
use ceasefire_core::RuleError;

/// Probability that `target` leaves its hex after `unit`'s attack now —
/// destroyed, or forced to retreat (R-COMBAT-06: strength left ≤
/// `retreat.max_strength`, or heavy losses at low readiness). A retreat
/// that finds no free hex is not checked here (the lesson map is staged
/// so that one exists); `fortified_hold` strongholds never vacate.
pub fn vacate_chance(s: &GameState, unit: UnitId, target: UnitId) -> Result<f64, RuleError> {
    let d = s.unit(target).ok_or(RuleError::UnknownUnit(target.0))?;
    vacate_chance_at(s, unit, target, d.strength)
}

/// [`vacate_chance`] if the target had `strength` steps: the attacker's
/// shots and hit chance do not depend on the defender's strength, so this
/// prices a fight after earlier losses (a bombardment) without playing it.
pub fn vacate_chance_at(
    s: &GameState,
    unit: UnitId,
    target: UnitId,
    strength: u8,
) -> Result<f64, RuleError> {
    let f = s.forecast_attack(unit, target)?;
    let d = s.unit(target).ok_or(RuleError::UnknownUnit(target.0))?;
    if strength == 0 {
        return Ok(1.0);
    }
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
    let dist = hits_distribution(&[(v.n, v.p)], u32::from(strength));
    Ok(dist
        .iter()
        .enumerate()
        .filter(|(k, _)| {
            let left = u32::from(strength).saturating_sub(*k as u32);
            left == 0
                || (!holds
                    && (left <= u32::from(r.max_strength)
                        || (*k as u32 >= u32::from(r.heavy_loss_steps)
                            && back.readiness_pct < r.low_readiness_pct)))
        })
        .map(|(_, p)| p)
        .sum())
}

/// R-COMBAT-04: the distribution of `target`'s losses to `artillery`'s
/// bombardment now (index = steps lost, capped at its strength).
pub fn bombard_losses(
    s: &GameState,
    artillery: UnitId,
    target: UnitId,
) -> Result<Vec<f64>, RuleError> {
    let input = s.explain_bombard(artillery, target)?;
    let p = fire_params(&s.data().rules.combat, &input);
    let d = s.unit(target).ok_or(RuleError::UnknownUnit(target.0))?;
    Ok(hits_distribution(&[(p.n, p.p)], u32::from(d.strength)))
}

/// R-COMBAT-05, R-COMBAT-06: probability that `target`, with no hex to
/// retreat to (a pocket), is destroyed by `attacks` attacks of `unit` in a
/// row: its own losses, or the extra `retreat.blocked_extra_losses` each
/// time it must retreat. Every attack is priced with the forecast of the
/// first one — a lower bound, since later attacks strip entrenchment and
/// only get better.
pub fn pocket_destroy_chance(
    s: &GameState,
    unit: UnitId,
    target: UnitId,
    attacks: u32,
) -> Result<f64, RuleError> {
    let f = s.forecast_attack(unit, target)?;
    let d = s.unit(target).ok_or(RuleError::UnknownUnit(target.0))?;
    let [_, back] = s.explain_attack(unit, target)?;
    let r = &s.data().rules.retreat;
    let v = f.exchange.vs_defender;
    let low = back.readiness_pct < r.low_readiness_pct;
    // alive[k]: probability the target is still there with k steps.
    let mut alive = vec![0.0; usize::from(d.strength) + 1];
    alive[usize::from(d.strength)] = 1.0;
    let mut destroyed = 0.0;
    for _ in 0..attacks {
        let mut next = vec![0.0; alive.len()];
        for (str, &w) in alive.iter().enumerate().filter(|(_, w)| **w > 0.0) {
            let dist = hits_distribution(&[(v.n, v.p)], str as u32);
            for (k, p) in dist.iter().enumerate() {
                let left = str - k;
                let retreats = left <= usize::from(r.max_strength)
                    || (k >= usize::from(r.heavy_loss_steps) && low);
                let left = if retreats {
                    left.saturating_sub(usize::from(r.blocked_extra_losses))
                } else {
                    left
                };
                if left == 0 {
                    destroyed += w * p;
                } else {
                    next[left] += w * p;
                }
            }
        }
        alive = next;
    }
    Ok(destroyed)
}
