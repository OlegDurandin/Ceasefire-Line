//! R-AIR-02/03: observed MPP exchange for completed strikes on covered units.

use std::collections::BTreeMap;

use ceasefire_core::game::{Command, Event, GameState};
use ceasefire_core::tech::TechBranch;
use serde::Serialize;

use crate::balance::step_mpp;

#[derive(Debug, Clone, Serialize)]
struct Sam {
    class: String,
    strength: u8,
    readiness_pct: u8,
    shots: u32,
    hit_probability: f64,
    loss_steps: u8,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Strike {
    seed: u64,
    side: u8,
    turn: u32,
    ew_level: u8,
    target_class: String,
    target_entrenchment: u8,
    target_step_mpp: f64,
    aircraft_class: String,
    aircraft_step_mpp: f64,
    sams: Vec<Sam>,
    return_loss_steps: u8,
    air_battle_loss_steps: u8,
    target_loss_steps: u8,
    aircraft_loss_mpp: f64,
    target_loss_mpp: f64,
}

impl Strike {
    pub(crate) fn side(&self) -> u8 {
        self.side
    }
}

/// Replay only a covered unit strike on a snapshot. The policy sees the real
/// state and supplies the same command to the usual phase runner afterwards.
pub(crate) fn observe(state: &GameState, command: &Command, seed: u64) -> Option<Strike> {
    let Command::AirStrike { unit, target } = command else {
        return None;
    };
    let aircraft = state.air_unit(*unit)?;
    let victim = state.unit(*target)?;
    let actor = (aircraft.side, aircraft.nation.as_deref());
    if state.covering_sams(actor, victim.hex).is_empty() {
        return None;
    }
    let rules = &state.data().rules.readiness;
    let events = state.clone().apply(command.clone()).ok()?;
    let (target_loss_steps, return_loss_steps) = events.iter().find_map(|e| match e {
        Event::AirStrike {
            losses,
            return_losses,
            ..
        } => Some((*losses, *return_losses)),
        _ => None,
    })?;
    let mut sams = Vec::new();
    let mut air_battle_loss_steps = 0u8;
    for event in events {
        match event {
            Event::SamFire {
                target,
                sam,
                params,
                losses,
            } if target == *unit => {
                let sam = state.unit(sam)?;
                sams.push(Sam {
                    class: sam.class.clone(),
                    strength: sam.strength,
                    readiness_pct: sam.readiness_pct(rules),
                    shots: params.n,
                    hit_probability: params.p,
                    loss_steps: losses,
                });
            }
            Event::AirBattle { a, a_losses, .. } if a == *unit => {
                air_battle_loss_steps = air_battle_loss_steps.saturating_add(a_losses);
            }
            Event::AirBattle { b, b_losses, .. } if b == *unit => {
                air_battle_loss_steps = air_battle_loss_steps.saturating_add(b_losses);
            }
            _ => {}
        }
    }
    if sams.is_empty() {
        return None;
    }
    let aircraft_step_mpp = step_mpp(state.data(), &aircraft.class).ok()?;
    let target_step_mpp = step_mpp(state.data(), &victim.class).ok()?;
    let sam_steps = sams.iter().map(|s| u32::from(s.loss_steps)).sum();
    let (aircraft_loss_mpp, target_loss_mpp) = exchange_mpp(
        aircraft_step_mpp,
        target_step_mpp,
        sam_steps,
        return_loss_steps,
        target_loss_steps,
    );
    Some(Strike {
        seed,
        side: aircraft.side.0,
        turn: state.turn(),
        ew_level: state.side(aircraft.side)?.tech.level(TechBranch::Ew).ok()?,
        target_class: victim.class.clone(),
        target_entrenchment: victim.entrenchment,
        target_step_mpp,
        aircraft_class: aircraft.class.clone(),
        aircraft_step_mpp,
        sams,
        return_loss_steps,
        air_battle_loss_steps,
        target_loss_steps,
        aircraft_loss_mpp,
        target_loss_mpp,
    })
}

fn exchange_mpp(air: f64, target: f64, sam: u32, back: u8, damage: u8) -> (f64, f64) {
    (
        air * f64::from(sam + u32::from(back)),
        target * f64::from(damage),
    )
}

#[derive(Default, Serialize)]
pub(crate) struct Group {
    pub strikes: u32,
    pub aircraft_loss_mpp: f64,
    pub target_loss_mpp: f64,
    pub loss_ratio: Option<f64>,
}

pub(crate) fn groups<'a>(
    strikes: impl Iterator<Item = &'a Strike>,
    last_turn: u32,
) -> BTreeMap<u8, BTreeMap<&'static str, Group>> {
    let mut sides = BTreeMap::<u8, BTreeMap<_, Group>>::new();
    for strike in strikes.filter(|s| s.turn <= last_turn) {
        let count = match strike.sams.len() {
            1 => "1",
            2 => "2",
            _ => "3+",
        };
        let row = sides
            .entry(strike.side)
            .or_default()
            .entry(count)
            .or_default();
        row.strikes += 1;
        row.aircraft_loss_mpp += strike.aircraft_loss_mpp;
        row.target_loss_mpp += strike.target_loss_mpp;
        row.loss_ratio =
            (row.target_loss_mpp > 0.0).then(|| row.aircraft_loss_mpp / row.target_loss_mpp);
    }
    sides
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_air_03_exchange_counts_sam_and_return_fire_and_groups_early_strikes() {
        let (lost, damage) = exchange_mpp(25.0, 6.0, 2, 1, 4);
        assert_eq!((lost, damage), (75.0, 24.0));
        let make = |turn, count, damage| Strike {
            seed: 1,
            side: 1,
            turn,
            ew_level: 2,
            target_class: "infantry".into(),
            target_entrenchment: 0,
            target_step_mpp: 6.0,
            aircraft_class: "strike".into(),
            aircraft_step_mpp: 25.0,
            sams: (0..count)
                .map(|_| Sam {
                    class: "sam_mobile".into(),
                    strength: 8,
                    readiness_pct: 90,
                    shots: 2,
                    hit_probability: 0.5,
                    loss_steps: 1,
                })
                .collect(),
            return_loss_steps: 1,
            air_battle_loss_steps: 0,
            target_loss_steps: 4,
            aircraft_loss_mpp: lost,
            target_loss_mpp: damage,
        };
        let strikes = [
            make(1, 1, damage),
            make(5, 1, 0.0),
            make(3, 3, 0.0),
            make(6, 2, damage),
        ];
        let g = groups(strikes.iter(), 5);
        assert_eq!(g[&1]["1"].strikes, 2);
        assert_eq!(g[&1]["1"].loss_ratio, Some(150.0 / 24.0));
        assert_eq!(g[&1]["3+"].loss_ratio, None);
        assert!(!g[&1].contains_key("2"));
    }
}
