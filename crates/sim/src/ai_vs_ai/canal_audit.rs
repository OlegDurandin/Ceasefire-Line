//! R-MOVE-02 and R-AIR-03 metrics for scenarios with a contested canal.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ceasefire_core::data::UnitTag;
use ceasefire_core::scenario::axial_to_offset;

use super::{
    air_metrics, strike_diagnostics, AirMetrics, Command, Event, Game, GameState, Hex, SideId,
    UnitId,
};

#[derive(Debug, Clone, Default)]
pub(super) struct CanalAudit {
    west_turn: Option<u32>,
    covered_cutoff: Option<usize>,
    strikes: [[u32; 2]; 2],
    pub(super) first_bridge: Option<u32>,
    roller_shore: Option<(u32, Hex)>,
    pub(super) roller_deployed: Option<u32>,
    pub(super) sam_ground_losses: u32,
    pub(super) eastern_units: usize,
    pub(super) unsupplied_eastern_units: usize,
}

impl CanalAudit {
    pub(super) fn roller_units(state: &GameState) -> Vec<UnitId> {
        state
            .units()
            .filter(|unit| {
                unit.side == SideId(0)
                    && state
                        .data()
                        .units
                        .get(&unit.class)
                        .is_ok_and(|class| class.has_tag(UnitTag::RollerBridge))
            })
            .map(|unit| unit.id)
            .collect()
    }

    /// R-MOVE-02: record the first Israeli roller bridge on the east edge of the canal.
    pub(super) fn observe_roller(
        &mut self,
        state: &GameState,
        bank: &BTreeSet<Hex>,
        rollers: &[UnitId],
    ) {
        if self.roller_shore.is_some() {
            return;
        }
        let reached = rollers
            .iter()
            .filter_map(|&id| state.unit(id))
            .find(|unit| {
                !bank.contains(&unit.hex)
                    && unit.hex.neighbors().into_iter().any(|other| {
                        bank.contains(&other) && state.map().has_canal(unit.hex, other)
                    })
            });
        if let Some(unit) = reached {
            self.roller_shore = Some((state.turn(), unit.hex));
        }
    }

    /// Partition the phase at the first ground movement into the west bank.
    pub(super) fn record_air_phase(
        &mut self,
        bank: &BTreeSet<Hex>,
        turn: u32,
        events: &[Event],
        aircraft: &BTreeSet<UnitId>,
        air: AirMetrics,
        covered_before_phase: usize,
    ) {
        let add = |window: &mut [u32; 2], metrics: AirMetrics| {
            for (total, bucket) in window.iter_mut().zip(metrics.strikes) {
                *total += bucket.strikes;
            }
        };
        if self.west_turn.is_some() {
            add(&mut self.strikes[1], air);
            return;
        }
        let crossing = events.iter().position(|event| match event {
            Event::UnitMoved { path, .. } | Event::Transferred { path, .. } => {
                path.iter().any(|hex| bank.contains(hex))
            }
            Event::Advanced { to, .. } => bank.contains(to),
            _ => false,
        });
        if let Some(index) = crossing {
            let before = air_metrics(&[], &events[..index], aircraft);
            add(&mut self.strikes[0], before);
            add(
                &mut self.strikes[1],
                air_metrics(&[], &events[index + 1..], aircraft),
            );
            self.west_turn = Some(turn);
            self.covered_cutoff =
                Some(covered_before_phase + before.strikes[1].ground_strikes as usize);
        } else {
            add(&mut self.strikes[0], air);
        }
    }
}

/// R-MOVE-02: geographic bank, regardless of bridges or ownership.
pub(super) fn canal_bank(state: &GameState, seed: Hex) -> Result<BTreeSet<Hex>, String> {
    let passable = |hex| {
        state.map().cell(hex).is_some_and(|cell| {
            state
                .data()
                .terrain
                .get(&cell.terrain)
                .is_ok_and(|terrain| {
                    !terrain.def.impassable && (!terrain.def.requires_pass || cell.pass)
                })
        })
    };
    if !passable(seed) {
        return Err("canal audit bank seed is not passable".into());
    }
    let mut bank = BTreeSet::from([seed]);
    let mut queue = VecDeque::from([seed]);
    while let Some(hex) = queue.pop_front() {
        for next in hex.neighbors() {
            if !state.map().has_canal(hex, next) && passable(next) && bank.insert(next) {
                queue.push_back(next);
            }
        }
    }
    Ok(bank)
}

/// R-AIR-03, R-COMBAT-06: distinguish ground kills from air, attrition and
/// displacement. Replay only a ground attack directed at an enemy SAM.
pub(super) fn ground_sam_destroyed(state: &GameState, command: &Command) -> bool {
    let (Command::Attack { target, .. } | Command::Bombard { target, .. }) = command else {
        return false;
    };
    if state.active_side() != SideId(0)
        || !state.unit(*target).is_some_and(|unit| {
            unit.side == SideId(1)
                && state
                    .data()
                    .units
                    .get(&unit.class)
                    .is_ok_and(|class| class.sam_radius_km.is_some())
        })
    {
        return false;
    }
    state.clone().apply(command.clone()).is_ok_and(|events| {
        events
            .iter()
            .any(|event| matches!(event, Event::UnitDestroyed { unit } if unit == target))
    })
}

pub(super) fn canal_audit_summary(games: &[Game]) -> serde_json::Value {
    let audits = || games.iter().filter_map(|game| game.canal_audit.as_ref());
    let counts = |by_turn: fn(&CanalAudit) -> Option<u32>| {
        let mut counts = BTreeMap::<u32, usize>::new();
        for value in audits().filter_map(by_turn) {
            *counts.entry(value).or_default() += 1;
        }
        counts
    };
    let mut roller_shore_hexes = BTreeMap::<String, usize>::new();
    for (_, hex) in audits().filter_map(|audit| audit.roller_shore) {
        let [col, row] = axial_to_offset(hex);
        *roller_shore_hexes
            .entry(format!("{col},{row}"))
            .or_default() += 1;
    }
    let mut result = serde_json::json!({
        "first_west_turn": counts(|audit| audit.west_turn),
        "first_new_bridge_turn": counts(|audit| audit.first_bridge),
        "first_roller_shore_turn": counts(|audit| audit.roller_shore.map(|(turn, _)| turn)),
        "first_roller_shore_hex": roller_shore_hexes,
        "first_roller_deployed_turn": counts(|audit| audit.roller_deployed),
        "ground_sam_losses": audits().map(|audit| audit.sam_ground_losses).sum::<u32>(),
        "games_with_ground_sam_losses": audits().filter(|audit| audit.sam_ground_losses > 0).count(),
        "formation_isolated_at_end": audits().filter(|audit| audit.eastern_units > 0
            && audit.eastern_units == audit.unsupplied_eastern_units).count(),
        "no_surviving_eastern_formation": audits().filter(|audit| audit.eastern_units == 0).count(),
        "eastern_units_at_end": audits().map(|audit| audit.eastern_units).sum::<usize>(),
        "unsupplied_eastern_units_at_end": audits().map(|audit| audit.unsupplied_eastern_units).sum::<usize>(),
    });
    for (window, name) in ["before_west", "after_west"].into_iter().enumerate() {
        let crossed = || {
            games.iter().filter_map(|game| {
                let audit = game.canal_audit.as_ref()?;
                Some((game, audit, audit.covered_cutoff?))
            })
        };
        let mut strikes = [0u32; 2];
        for (_, audit, _) in crossed() {
            for (total, part) in strikes.iter_mut().zip(audit.strikes[window]) {
                *total += part;
            }
        }
        let exchange = strike_diagnostics::groups(
            crossed().flat_map(|(game, _, cutoff)| {
                let (before, after) = game.covered_strikes.split_at(cutoff);
                [before, after][window]
                    .iter()
                    .filter(|strike| strike.side() == 0)
            }),
            u32::MAX,
        );
        result[name] = serde_json::json!({
            "outside_strikes": strikes[0],
            "covered_strikes": strikes[1],
            "exchange": exchange.get(&0),
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_move_02_canal_audit_splits_strikes_inside_crossing_turn() {
        let west = Hex::new(0, 0);
        let striker = UnitId(1);
        let params = ceasefire_core::combat::FireParams {
            n: 1,
            a: 1.0,
            d: 1.0,
            p: 0.3,
        };
        let strike = Event::AirStrike {
            unit: striker,
            target: UnitId(2),
            params,
            losses: 1,
            return_params: params,
            return_losses: 0,
        };
        let events = [
            Event::SamFire {
                target: striker,
                sam: UnitId(3),
                params,
                losses: 0,
            },
            strike.clone(),
            Event::Advanced {
                unit: UnitId(4),
                to: west,
                by_boat: true,
            },
            strike,
        ];
        let aircraft = BTreeSet::from([striker]);
        let air = air_metrics(&[], &events, &aircraft);
        let mut audit = CanalAudit::default();
        audit.record_air_phase(&BTreeSet::from([west]), 2, &events, &aircraft, air, 4);
        assert_eq!(audit.west_turn, Some(2));
        assert_eq!(audit.covered_cutoff, Some(5));
        assert_eq!(audit.strikes, [[0, 1], [1, 0]]);
    }
}
