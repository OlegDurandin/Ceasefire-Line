//! R-EVT-01: scenario events (trigger → conditions → effects), checked at
//! the start of every phase (R-TURN-01 step 1). Each event fires once,
//! unless it is `repeatable`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::RuleError;
use crate::hex::Hex;
use crate::side::SideId;
use crate::supply::SupplyMap;

use super::{Event, GameState, NmReason, Unit, UnitId, UnitSetup};

/// What an event waits for, and what its conditions test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Predicate {
    /// Turn number reached.
    Turn { turn: u32 },
    /// R-MOVE-06: hex controlled by `side`.
    HexControl { hex: Hex, side: SideId },
    /// R-NM-01: NM of `side` at or below `pct`.
    NmAtMost { side: SideId, pct: u8 },
    /// Steps lost by `side` so far.
    LossesAtLeast { side: SideId, steps: u32 },
    /// A ground unit of `side` within `km` (whole km) of `hex` (R-SCALE-01: km → hexes).
    UnitNear { side: SideId, hex: Hex, km: u32 },
    /// R-SUP-02: hex supply of `side` at `hex` (its supply map, as `supply_vp`
    /// counts it) at least `min`, as the state stands when events are checked.
    SupplyAtHex { hex: Hex, side: SideId, min: u8 },
    /// R-MOVE-06: an objective hex passed from one side to another during the
    /// phase that just ended (its owner at the end of that phase differs from
    /// the owner at the end of the phase before; a first capture of a hex
    /// nobody held does not count). `to_side`: only a change to this side.
    ControlChanged { hex: Hex, to_side: Option<SideId> },
    /// R-EVT-01 (stage 4b): the nation is out of the war (`nation_ceasefire`).
    NationCeasefire { nation: String },
    /// R-EVT-01 (stage 4b): steps lost by the nation's units (ground and air) so far.
    NationLosses { nation: String, steps: u32 },
    /// R-EVT-01 (stage 4b): objectives in the nation's hexes (map
    /// `nation_legend`) not held by its side — at least `count`, or, without
    /// it, all of them (a nation with no objectives never loses them).
    NationObjectivesLost { nation: String, count: Option<u32> },
    /// R-EVT-02 hint (stage 4b step 8.0b): the ground weight of `side` near
    /// the nation — strength × best ground attack (soft or hard) of its
    /// ground combat units within `km` (R-SCALE-01) of a ground unit of the
    /// nation — is at least `ratio_pct` % of the nation's ground weight.
    /// HQs and units of nations in ceasefire count for neither; a nation
    /// with no ground weight left — holds.
    ForceRatio {
        side: SideId,
        nation: String,
        km: u32,
        ratio_pct: u32,
    },
    /// Any of the predicates holds.
    AnyOf { of: Vec<Predicate> },
    /// All of the predicates hold.
    AllOf { of: Vec<Predicate> },
    /// Stage 4b step 8.3: the predicate does not hold (two events of one
    /// outcome — e.g. ceasefire windows by different causes — exclude each other).
    Not { of: Box<Predicate> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    /// R-NAV-03: withdraw MPP after income on the affected side's phases.
    DistantBlockade {
        side: SideId,
        mpp: u32,
        phases: u32,
    },
    /// Units appear; an occupied hex falls back to the nearest free own hex.
    Reinforcements {
        units: Vec<UnitSetup>,
    },
    Mpp {
        side: SideId,
        amount: i32,
    },
    Nm {
        side: SideId,
        change: i32,
    },
    /// R-EVT-01: the ceasefire date moves (negative = earlier).
    ShiftLastTurn {
        turns: i32,
    },
    SetLastTurn {
        turn: u32,
    },
    /// Localisation key of a message shown to the players.
    Message {
        key: String,
    },
    /// Morale of every ground unit of `side` changes, within 0 and the side's NM.
    UnitsMorale {
        side: SideId,
        change: i32,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// R-NM-02: the exits of `side` open (e.g. a withdrawal order).
    OpenExits {
        side: SideId,
    },
    /// R-EVT-01: an active unit identified by its name key leaves the map.
    WithdrawUnit {
        side: SideId,
        name: String,
    },
    /// Entrenchment of every ground unit of `side` changes, within 0 and the terrain's maximum.
    UnitsEntrenchment {
        side: SideId,
        change: i32,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// Readiness of every ground unit of `side` drops by `pct` points until
    /// the start of that side's next phase (like fatigue).
    UnitsReadinessPenalty {
        side: SideId,
        pct: u8,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// R-MOVE-02: a bridge (or ferry) on the side `a`|`b` is blown up.
    DestroyBridge {
        a: Hex,
        b: Hex,
    },
    /// R-ECO-01: the objective's MPP income × `mult` (rounded half up) in the
    /// next `phases` phases of whoever holds it; a new one on the same hex
    /// replaces the old.
    ObjectiveIncomeMod {
        hex: Hex,
        mult: f64,
        phases: u32,
    },
    /// R-EVT-01 (stage 4b): the nation leaves the war (see `nations.rs`).
    NationCeasefire {
        nation: String,
    },
    /// R-MOVE-06 (stage 4b): the closed border of `side` to `nation` opens.
    OpenBorder {
        side: SideId,
        nation: String,
    },
}

/// R-ECO-01: an objective income modifier in force (`Effect::ObjectiveIncomeMod`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IncomeMod {
    pub mult: f64,
    /// Owner phases still to come with the modifier.
    pub phases_left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioEvent {
    pub id: String,
    /// R-UI-07: shown as a window with the historical text until clicked —
    /// by default once per game per `window_group`, or per event id without
    /// one (the client's setting «Окна событий»; the core reports `first`).
    pub important: bool,
    /// R-UI-07: the window's title key (client data; the core does not use it).
    pub window: Option<String>,
    /// R-UI-07, R-EVT-01 (designer, 2026-11-29): events of one group share the
    /// «first firing»: only the group's first firing in the game is `first`.
    /// `None`: per event id.
    #[serde(default)]
    pub window_group: Option<String>,
    /// Fires every time its trigger and conditions hold at a check, not once.
    pub repeatable: bool,
    /// Only checked at the start of this side's phase; `None` = every phase.
    pub phase_of: Option<SideId>,
    pub trigger: Predicate,
    pub conditions: Vec<Predicate>,
    pub effects: Vec<Effect>,
}

/// The predicate has a `not` anywhere in it.
fn has_not(p: &Predicate) -> bool {
    match p {
        Predicate::Not { .. } => true,
        Predicate::AnyOf { of } | Predicate::AllOf { of } => of.iter().any(has_not),
        _ => false,
    }
}

impl GameState {
    /// `supply`: supply maps by side, counted once per check (`SupplyAtHex`).
    pub(super) fn holds(
        &self,
        p: &Predicate,
        supply: &mut BTreeMap<SideId, SupplyMap>,
    ) -> Result<bool, RuleError> {
        Ok(match p {
            Predicate::Turn { turn } => self.turn >= *turn,
            Predicate::HexControl { hex, side } => self.control.get(hex) == Some(side),
            Predicate::NmAtMost { side, pct } => self
                .side(*side)
                .is_some_and(|s| s.national_morale_pct <= *pct),
            Predicate::LossesAtLeast { side, steps } => {
                self.side(*side).is_some_and(|s| s.steps_lost >= *steps)
            }
            Predicate::UnitNear { side, hex, km } => {
                let r = crate::scale::range_in_hexes(f64::from(*km), self.hex_km);
                self.units
                    .values()
                    .any(|u| u.side == *side && u.hex.distance(*hex) <= r)
            }
            Predicate::SupplyAtHex { hex, side, min } => {
                if !supply.contains_key(side) {
                    supply.insert(*side, self.hex_supply(*side)?);
                }
                supply.get(side).is_some_and(|m| m.get(*hex) >= *min)
            }
            Predicate::ControlChanged { hex, to_side } => {
                self.objective_changes.get(hex).is_some_and(|(from, to)| {
                    from.is_some() && to.is_some() && to_side.is_none_or(|s| *to == Some(s))
                })
            }
            Predicate::NationCeasefire { .. }
            | Predicate::NationLosses { .. }
            | Predicate::NationObjectivesLost { .. }
            | Predicate::ForceRatio { .. } => self.holds_nation(p).unwrap_or(false),
            Predicate::AnyOf { of } => {
                for p in of {
                    if self.holds(p, supply)? {
                        return Ok(true);
                    }
                }
                false
            }
            Predicate::Not { of } => !self.holds(of, supply)?,
            Predicate::AllOf { of } => {
                for p in of {
                    if !self.holds(p, supply)? {
                        return Ok(false);
                    }
                }
                true
            }
        })
    }

    fn all_hold(
        &self,
        ps: &[Predicate],
        supply: &mut BTreeMap<SideId, SupplyMap>,
    ) -> Result<bool, RuleError> {
        for p in ps {
            if !self.holds(p, supply)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// R-EVT-01, at the start of the active side's phase, in file order.
    pub(super) fn run_events(&mut self, events: &mut Vec<Event>) -> Result<(), RuleError> {
        let side = self.active_side();
        let mut supply = BTreeMap::new();
        let mut due: Vec<ScenarioEvent> = Vec::new();
        for e in self
            .events
            .iter()
            .filter(|e| e.repeatable || !self.fired_events.contains(&e.id))
            .filter(|e| e.phase_of.is_none_or(|s| s == side))
        {
            if self.holds(&e.trigger, &mut supply)? && self.all_hold(&e.conditions, &mut supply)? {
                due.push(e.clone());
            }
        }
        for e in due {
            // Stage 4b step 8.3: an event guarded by `not` is checked again
            // just before it fires — an earlier event of this check may have
            // done what it waits not to have happened (one nation, two exits).
            let guarded = has_not(&e.trigger) || e.conditions.iter().any(has_not);
            if guarded
                && !(self.holds(&e.trigger, &mut supply)?
                    && self.all_hold(&e.conditions, &mut supply)?)
            {
                continue;
            }
            // R-UI-07: the client decides on the window (setting «Окна событий»);
            // the core reports the data flag and whether this event's group
            // (or its id, without a group) fires for the first time in the game.
            let first_id = self.fired_events.insert(e.id.clone());
            let first = match &e.window_group {
                Some(g) => self.fired_groups.insert(g.clone()),
                None => first_id,
            };
            events.push(Event::ScenarioEventFired {
                id: e.id.clone(),
                important: e.important,
                first,
                effects: e.effects.clone(),
            });
            for effect in &e.effects {
                self.apply_effect(&e.id, effect, events)?;
            }
        }
        // R-NM-02: a side with no nation left at war ends the game.
        self.check_ceasefire_end(events);
        Ok(())
    }

    pub(super) fn apply_effect(
        &mut self,
        event_id: &str,
        effect: &Effect,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        match effect {
            Effect::Reinforcements { units } => {
                for u in units {
                    self.place_reinforcement(u, events)?;
                }
            }
            Effect::Mpp { side, amount } => {
                let s = self.side_state_mut(*side)?;
                s.mpp = s.mpp.saturating_add_signed(*amount);
                let total = s.mpp;
                events.push(Event::MppChanged {
                    side: *side,
                    amount: *amount,
                    total,
                });
            }
            Effect::DistantBlockade { side, mpp, phases } => {
                self.side_state(*side)?;
                self.set_distant_blockade(*side, event_id, *mpp, *phases);
            }
            Effect::Nm { side, change } => {
                self.change_nm(
                    *side,
                    *change,
                    NmReason::ScenarioEvent {
                        id: event_id.to_owned(),
                    },
                    events,
                )?;
            }
            Effect::ShiftLastTurn { turns } => {
                if let Some(last) = self.last_turn {
                    let new = last.saturating_add_signed(*turns).max(self.turn);
                    self.set_last_turn(new, events);
                }
            }
            Effect::SetLastTurn { turn } => self.set_last_turn((*turn).max(self.turn), events),
            Effect::Message { key } => events.push(Event::Message { key: key.clone() }),
            Effect::UnitsMorale {
                side,
                change,
                nation,
            } => {
                let cap = i32::from(self.morale_cap(*side)?);
                for unit in self.ground_units_mut(*side, nation.as_deref())? {
                    unit.morale_pct = (i32::from(unit.morale_pct) + change).clamp(0, cap) as u8;
                }
                events.push(Event::UnitsMoraleChanged {
                    side: *side,
                    change: *change,
                    nation: nation.clone(),
                });
            }
            Effect::UnitsEntrenchment {
                side,
                change,
                nation,
            } => {
                let ids: Vec<UnitId> = self
                    .ground_units_mut(*side, nation.as_deref())?
                    .iter()
                    .map(|u| u.id)
                    .collect();
                for id in ids {
                    let Some(hex) = self.units.get(&id).map(|u| u.hex) else {
                        continue;
                    };
                    let max = i32::from(self.entrenchment_cap(hex)?);
                    if let Some(unit) = self.units.get_mut(&id) {
                        unit.entrenchment =
                            (i32::from(unit.entrenchment) + change).clamp(0, max) as u8;
                    }
                }
                events.push(Event::UnitsEntrenchmentChanged {
                    side: *side,
                    change: *change,
                    nation: nation.clone(),
                });
            }
            Effect::OpenExits { side } => {
                self.open_exits(*side);
                events.push(Event::ExitsOpened { side: *side });
            }
            Effect::WithdrawUnit { side, name } => {
                self.withdraw_unit(*side, name, events)?;
            }
            Effect::UnitsReadinessPenalty { side, pct, nation } => {
                for unit in self.ground_units_mut(*side, nation.as_deref())? {
                    unit.event_penalty_pct = unit.event_penalty_pct.saturating_add(*pct).min(100);
                }
                events.push(Event::UnitsReadinessPenalty {
                    side: *side,
                    pct: *pct,
                    nation: nation.clone(),
                });
            }
            Effect::DestroyBridge { a, b } => {
                if self.map.has_crossing(*a, *b) {
                    self.map.destroy_bridge(*a, *b)?;
                    events.push(Event::BridgeBlown { a: *a, b: *b });
                }
            }
            Effect::ObjectiveIncomeMod { hex, mult, phases } => {
                if *phases > 0 {
                    self.income_mods.insert(
                        *hex,
                        IncomeMod {
                            mult: *mult,
                            phases_left: *phases,
                        },
                    );
                } else {
                    self.income_mods.remove(hex);
                }
            }
            Effect::NationCeasefire { nation } => self.nation_ceasefire(nation, events)?,
            Effect::OpenBorder { side, nation } => self.open_border(*side, nation, events),
        }
        Ok(())
    }

    /// Ground units of `side` (R-EVT-01 effects on units).
    /// Ground units of `side` — of `nation` only, when given (R-EVT-01).
    fn ground_units_mut(
        &mut self,
        side: SideId,
        nation: Option<&str>,
    ) -> Result<Vec<&mut Unit>, RuleError> {
        let data = self.data.clone();
        let mut out = Vec::new();
        for unit in self
            .units
            .values_mut()
            .filter(|u| u.side == side && nation.is_none_or(|n| u.nation.as_deref() == Some(n)))
        {
            if data.units.get(&unit.class)?.target_class.is_ground() {
                out.push(unit);
            }
        }
        Ok(out)
    }

    fn set_last_turn(&mut self, turn: u32, events: &mut Vec<Event>) {
        self.last_turn = Some(turn);
        events.push(Event::CeasefireMoved { last_turn: turn });
    }

    /// The requested hex if free, else the nearest free hex the side controls
    /// (ties: lower (q, r)). No room at all is a data error.
    fn place_reinforcement(
        &mut self,
        u: &UnitSetup,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        let class = self.data.units.get(&u.class)?;
        if !class.target_class.is_ground() {
            return Err(RuleError::Unsupported(format!(
                "`{}`: air and naval reinforcements",
                u.class
            )));
        }
        let occupied = self.occupancy();
        let free = |h: &Hex| self.map.cell(*h).is_some() && !occupied.contains_key(h);
        let hex = if free(&u.hex) {
            u.hex
        } else {
            self.control
                .iter()
                .filter(|(h, s)| **s == u.side && free(h) && !self.map.is_closed(**h))
                .map(|(h, _)| *h)
                .min_by_key(|h| (h.distance(u.hex), *h))
                .ok_or_else(|| {
                    RuleError::InvalidData(format!("no room for reinforcement `{}`", u.class))
                })?
        };
        let id = UnitId(self.next_unit_id);
        self.next_unit_id += 1;
        let mut unit = Unit::from_setup(id, u, hex);
        unit.supply = u.supply.unwrap_or(0);
        unit.exp = self.arrival_exp(u.side, unit.exp);
        self.units.insert(id, unit);
        events.push(Event::UnitArrived {
            unit: id,
            class: u.class.clone(),
            hex,
        });
        Ok(())
    }
}
