//! R-TURN-01: game state. It changes only through [`GameState::apply`].

mod attack;
mod exits;
pub use attack::AttackModifiers;
mod aviation;
mod boosts;
mod bridge;
mod combats;
mod command;
mod economy;
mod events;
mod fog;
mod fortify;
pub use fog::{Contact, Observation, Visibility};
mod hq;
mod moves;
mod nations;
mod naval;
mod nm;
mod phase;
mod transfer;
mod umbrella;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use aviation::SourceImpact;
pub use aviation::{AirBase, AirDuel, AirError, AirStrikeForecast, AirUnit, MapEdge, OffMapBase};
pub use boosts::{PendingBoost, TechBoost};
pub use combats::{DeclaredAttack, PendingCombat};
pub use command::{Command, EndReason, Event, NmReason, Outcome, SetupWarning, VictoryLevel};
pub use events::{Effect, IncomeMod, Predicate, ScenarioEvent};
pub use nations::{
    scenario_nations, ClosedBorder, Decision, DecisionCost, DecisionError, DecisionStatus,
    NationCeasefire, WarSetup,
};
pub use umbrella::{HeliError, HeliForecast, SamFire, UmbrellaForecast};

use crate::data::{ap_to_halves, GameData, ReadinessRules, UnitClass, Variants};
use crate::error::RuleError;
use crate::hex::Hex;
use crate::map::HexMap;
use crate::movement::{Occupancy, Occupant};
use crate::rng::Pcg32;
use crate::side::SideId;
use crate::supply::{
    compute_supply, supply_tree, HqPosition, SupplyInput, SupplyMap, SupplyParams, SupplySource,
    SupplyTree,
};
use crate::tech::TechLevels;
use crate::unit::{fatigue_pct, readiness_pct};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnitId(pub u32);

/// R-UNIT-01: what the phase-start readiness was computed from: supply,
/// morale and experience then, and the HQ modifier (R-HQ-02) in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ReadinessBasis {
    pub supply: u8,
    pub morale_pct: u8,
    pub exp_stars: u8,
    pub hq_pct: i32,
    /// R-MODE-02: the side's difficulty readiness bonus, points (0 — none).
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub difficulty_pct: i32,
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

fn is_zero_i8(v: &i8) -> bool {
    *v == 0
}

/// A ground unit on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub class: String,
    pub side: SideId,
    pub hex: Hex,
    pub strength: u8,
    pub morale_pct: u8,
    /// Experience in hundredths of a star; formulas use whole stars.
    pub exp: u16,
    pub entrenchment: u8,
    /// Unit supply with inertia (see docs/decisions.md).
    pub supply: u8,
    pub zero_supply_phases: u8,
    /// R-UNIT-01 value before fatigue, set at the start of the own phase.
    pub base_readiness_pct: u8,
    /// R-UNIT-01: inputs of `base_readiness_pct` (for the UI's explanation).
    pub readiness_basis: ReadinessBasis,
    /// Fatigue counters, reset at the start of the own phase.
    pub attacks_made: u32,
    pub attacks_received: u32,
    pub ap_halves: u32,
    pub strikes_left: u32,
    pub can_move: bool,
    pub started_in_zoc: bool,
    /// Since the start of the own phase.
    pub moved: bool,
    pub fought: bool,
    /// Moved, attacked or fired this phase (no reinforcement, R-TURN-01).
    pub acted: bool,
    /// Steps added this phase (R-SUP-03 limit per phase).
    pub reinforced_steps: u8,
    pub hq_rating: Option<u8>,
    /// R-HQ-01: formation tag ("brigade of division N").
    pub formation: Option<String>,
    /// R-HQ-01: units attach only to HQs of the same nation.
    pub nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    pub model: Option<String>,
    /// R-UI-04: the formation's name (a locale key); the rules ignore it.
    pub name: Option<String>,
    /// R-HQ-01: optional manual pin.
    pub pinned_hq: Option<UnitId>,
    /// R-HQ-01: set at the start of each own phase.
    pub attached_hq: Option<UnitId>,
    /// R-HQ-02: HQ destroyed; stays unattached for the next own phase.
    pub hq_lost: bool,
    /// R-COMBAT-06: units that attacked this one in the current phase.
    pub attacked_by: Vec<UnitId>,
    /// R-MOVE-02: boat crossing penalty, until the next own phase.
    pub crossing_penalty_pct: u8,
    /// R-EVT-01: readiness penalty from a scenario event, until the next own phase.
    pub event_penalty_pct: u8,
    /// R-AIR-04: readiness lost after a helicopter landing, until the next own phase.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub landing_penalty_pct: u8,
    /// R-NAV-04: readiness lost after a sea landing, until the next own phase.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naval_landing_penalty_pct: u8,
    /// R-MOVE-07: occupied a hex after a won combat this phase; moves on
    /// through enemy ZOC until it attacks again or the phase ends.
    #[serde(default)]
    pub breakthrough: bool,
    /// R-TURN-02: at night the first hex of the phase off a road or into
    /// enemy ZOC costs `movement.night_ap_penalty` more; set at phase start.
    #[serde(default)]
    pub night_surcharge_due: bool,
}

impl Unit {
    /// A fresh unit from scenario data, placed at `hex`; phase-start refresh
    /// fills in supply, readiness and AP.
    pub fn from_setup(id: UnitId, u: &UnitSetup, hex: Hex) -> Self {
        Self {
            id,
            class: u.class.clone(),
            side: u.side,
            hex,
            strength: u.strength,
            morale_pct: u.morale_pct.min(100),
            exp: u.exp,
            entrenchment: u.entrenchment,
            supply: 0,
            zero_supply_phases: 0,
            base_readiness_pct: 0,
            readiness_basis: ReadinessBasis::default(),
            attacks_made: 0,
            attacks_received: 0,
            ap_halves: 0,
            strikes_left: 0,
            can_move: false,
            started_in_zoc: false,
            moved: false,
            fought: false,
            acted: false,
            reinforced_steps: 0,
            hq_rating: u.hq_rating,
            formation: u.formation.clone(),
            nation: u.nation.clone(),
            model: u.model.clone(),
            name: u.name.clone(),
            pinned_hq: None,
            attached_hq: None,
            hq_lost: false,
            attacked_by: Vec::new(),
            crossing_penalty_pct: 0,
            event_penalty_pct: 0,
            landing_penalty_pct: 0,
            naval_landing_penalty_pct: 0,
            breakthrough: false,
            night_surcharge_due: false,
        }
    }

    pub fn exp_stars(&self) -> u8 {
        u8::try_from(self.exp / 100).unwrap_or(u8::MAX)
    }

    /// R-UNIT-01: readiness including fatigue.
    pub fn readiness_pct(&self, rules: &ReadinessRules) -> u8 {
        let fatigue = fatigue_pct(rules, self.attacks_made, self.attacks_received);
        let crossing = i32::from(self.crossing_penalty_pct)
            + i32::from(self.event_penalty_pct)
            + i32::from(self.landing_penalty_pct)
            + i32::from(self.naval_landing_penalty_pct);
        (i32::from(self.base_readiness_pct) + fatigue - crossing).clamp(0, 100) as u8
    }

    /// Returns the steps actually lost.
    fn lose_steps(&mut self, steps: u8, morale_per_step: u8) -> u8 {
        let lost = steps.min(self.strength);
        self.strength -= lost;
        self.morale_pct = self
            .morale_pct
            .saturating_sub(lost.saturating_mul(morale_per_step));
        lost
    }
}

/// R-ECO-01, GDD section 16: parameters of a new game that the scenario does
/// not hold — the difficulty (bonuses of the AI's side). The client and
/// `sim` pass them when the game is created; saves keep them beside the
/// command log, so a replay reproduces the game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewGameOptions {
    /// R-MODE-01: optional new-game override, like other scenario variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog: Option<bool>,
    /// Side id → income bonus percent (`SideState::income_bonus_pct`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub income_bonus_pct: BTreeMap<u8, i16>,
    /// Side id → experience stars added to every unit of the side (`SideState::exp_bonus`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exp_bonus: BTreeMap<u8, u8>,
    /// Side id → spotting bonus, hexes (`SideState::spotting_bonus`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub spotting_bonus: BTreeMap<u8, u8>,
    /// Side id → readiness bonus, points (`SideState::readiness_bonus_pct`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub readiness_bonus_pct: BTreeMap<u8, i8>,
}

impl NewGameOptions {
    /// R-MODE-02: the bonuses of difficulty `level` — the AI's ones for
    /// `ai_side`, the player's experience stars (`player_exp_bonus`, level 1)
    /// for every side in `players` (replaces earlier ones; a zero player
    /// bonus writes nothing).
    pub fn set_difficulty(
        &mut self,
        ai_side: u8,
        players: &[u8],
        level: &crate::data::DifficultyLevel,
    ) {
        self.income_bonus_pct
            .insert(ai_side, level.income_bonus_pct);
        self.exp_bonus.insert(ai_side, level.exp_bonus);
        self.spotting_bonus.insert(ai_side, level.spotting_bonus);
        if level.readiness_bonus_pct != 0 {
            self.readiness_bonus_pct
                .insert(ai_side, level.readiness_bonus_pct);
        } else {
            self.readiness_bonus_pct.remove(&ai_side);
        }
        for &p in players.iter().filter(|&&p| p != ai_side) {
            if level.player_exp_bonus > 0 {
                self.exp_bonus.insert(p, level.player_exp_bonus);
            } else {
                self.exp_bonus.remove(&p);
            }
        }
    }

    /// Writes the options into the scenario's sides (an unknown side is an error).
    pub fn apply(&self, setup: &mut ScenarioSetup) -> Result<(), RuleError> {
        if let Some(fog) = self.fog {
            setup.variants.insert("fog".into(), fog);
        }
        fn side_of(sides: &mut [SideState], side: u8) -> Result<&mut SideState, RuleError> {
            sides
                .iter_mut()
                .find(|s| s.id == SideId(side))
                .ok_or_else(|| invalid(format!("difficulty bonus for unknown side {side}")))
        }
        // R-MODE-02: MPP and readiness penalties (levels 1–2) scaled by the side's `difficulty_scale_easy`.
        for (&side, &pct) in &self.income_bonus_pct {
            let s = side_of(&mut setup.sides, side)?;
            let scaled = scaled_penalty(i32::from(pct), s.difficulty_scale_easy_pct)
                .max(i32::from(MIN_INCOME_BONUS_PCT));
            s.income_bonus_pct = i16::try_from(scaled).unwrap_or(MIN_INCOME_BONUS_PCT);
        }
        for (&side, &stars) in &self.exp_bonus {
            side_of(&mut setup.sides, side)?.exp_bonus = stars;
        }
        for (&side, &hexes) in &self.spotting_bonus {
            side_of(&mut setup.sides, side)?.spotting_bonus = hexes;
        }
        for (&side, &pct) in &self.readiness_bonus_pct {
            let s = side_of(&mut setup.sides, side)?;
            let scaled = scaled_penalty(i32::from(pct), s.difficulty_scale_easy_pct).max(-100);
            s.readiness_bonus_pct = i8::try_from(scaled).unwrap_or(-100);
        }
        Ok(())
    }
}

/// GDD section 16: experience (hundredths of a star) of a new unit of a
/// side with `stars` of difficulty bonus, capped at `max`; a unit already
/// above the cap keeps its experience.
pub fn with_exp_bonus(exp: u16, stars: u8, max: u16) -> u16 {
    if stars == 0 {
        return exp;
    }
    exp.saturating_add(u16::from(stars) * 100).min(max.max(exp))
}

/// R-MODE-02: the side's difficulty readiness bonus, points.
fn side_readiness_bonus(sides: &[SideState], side: SideId) -> i8 {
    sides
        .iter()
        .find(|s| s.id == side)
        .map_or(0, |s| s.readiness_bonus_pct)
}

fn side_exp_bonus(sides: &[SideState], side: SideId) -> u8 {
    sides
        .iter()
        .find(|s| s.id == side)
        .map_or(0, |s| s.exp_bonus)
}

/// R-ECO-01: bounds of `SideState::income_bonus_pct`.
pub const MIN_INCOME_BONUS_PCT: i16 = -100;
pub const MAX_INCOME_BONUS_PCT: i16 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SideState {
    pub id: SideId,
    pub tech: TechLevels,
    /// R-NM-01: caps unit morale.
    pub national_morale_pct: u8,
    /// MPP on hand.
    pub mpp: u32,
    /// R-ECO-01: scenario base income per phase.
    pub base_income: u32,
    /// R-ECO-03: how many units of each class may be bought ("above the schedule").
    #[serde(default)]
    pub purchase_limits: BTreeMap<String, u32>,
    /// R-ECO-03, R-UI-07: limit classes marked «альтернатива» (fought elsewhere historically).
    #[serde(default)]
    pub purchase_alt: BTreeSet<String>,
    /// Bought so far, destroyed ones included.
    #[serde(default)]
    pub purchased: BTreeMap<String, u32>,
    /// R-NM-01: NM lost per `steps_per_loss` steps (1; Israel 2).
    pub loss_sensitivity: u8,
    /// Steps lost so far.
    #[serde(default)]
    pub steps_lost: u32,
    /// R-TURN-02: unit classes of this side that fight at night without the
    /// AP and attack penalties (scenario property; class tag `night_combat`
    /// works everywhere).
    #[serde(default)]
    pub night_combat: Vec<String>,
    /// R-ECO-01, GDD section 16: difficulty — income bonus of this side in
    /// percent (the AI's side; −100..=1000, 0 = none). Set when the game is
    /// created, not by the scenario; saves without it read 0.
    #[serde(default)]
    pub income_bonus_pct: i16,
    /// GDD section 16: difficulty — experience stars added to every unit of
    /// this side when it appears (start units, event reinforcements,
    /// purchases), capped by `experience.max`. Saves without it read 0.
    #[serde(default)]
    pub exp_bonus: u8,
    /// R-MODE-01: spotting bonus in hexes when fog of war is enabled.
    #[serde(default)]
    pub spotting_bonus: u8,
    /// GDD section 16, R-MODE-02 (variant of 2026-11-30): difficulty —
    /// readiness of every unit of this side, percentage points, added like
    /// the HQ modifier to the start readiness and to every phase-start
    /// recomputation (so the recovery ceiling moves with it), clamped to
    /// 0..=100. Saves without it read 0.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub readiness_bonus_pct: i8,
    /// GDD section 16, R-MODE-02 (rev 265): the scenario's
    /// `difficulty_scale_easy` of this side in hundredths (100 = 1):
    /// multiplies the MPP and readiness penalties (negative bonuses, levels
    /// 1–2) the side gets as the AI, rounded half up in magnitude;
    /// experience is not scaled. Saves without it read 100.
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub difficulty_scale_easy_pct: u16,
}

fn hundred() -> u16 {
    100
}

fn is_hundred(v: &u16) -> bool {
    *v == 100
}

/// R-MODE-02 (GDD rev 265): a penalty (negative bonus, levels 1–2) times
/// `scale_pct`/100, its magnitude rounded half up; zero and positive
/// bonuses (levels 3–5) are not scaled.
pub fn scaled_penalty(bonus: i32, scale_pct: u16) -> i32 {
    if bonus >= 0 {
        return bonus;
    }
    -((-bonus * i32::from(scale_pct) + 50) / 100)
}

/// R-NM-01, R-NM-02: objective city.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objective {
    pub hex: Hex,
    /// NM lost by the side that loses it (5..15).
    pub nm_value: u8,
    /// Victory points for the side holding it at the end.
    pub vp: i32,
    /// R-ECO-01: MPP each own phase to the side holding it (GDD section 14).
    #[serde(default)]
    pub income: u32,
}

/// R-NM-01: "+1 per turn for holding a bridgehead or key hex".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyHex {
    pub hex: Hex,
    pub side: SideId,
    pub nm_per_turn: u8,
}

/// R-NM-02: a side wins by date if its VP margin reaches these values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VictoryThreshold {
    pub side: SideId,
    pub decisive: i32,
    pub victory: i32,
}

/// R-ECO-01: a city's MPP value; income = value × owner's supply there / max.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityValue {
    pub hex: Hex,
    pub value: u32,
}

/// R-ECO-01: scenario income event (airlift, emergency deliveries), per phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledIncome {
    pub side: SideId,
    pub from_turn: u32,
    /// Inclusive; `None` = until the end.
    pub until_turn: Option<u32>,
    pub amount: u32,
}

/// R-ECO-02: a bought unit on its way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrival {
    pub side: SideId,
    pub class: String,
    pub turn: u32,
    /// Variant `arrival_choice`: the source the buyer chose (still checked on arrival).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Hex>,
}

/// R-SUP-01: source with base value and current (captured) value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceState {
    pub base: u8,
    pub current: u8,
    /// R-SUP-01 `stockpile`: isolated owner phases still covered by the
    /// source's stores (spent cumulatively, never restored).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stockpile: u8,
    /// R-SUP-01 `stockpile`: the stores cover the source until its owner's
    /// next phase (one stockpile phase was spent at this phase's start).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stocked: bool,
}

impl SourceState {
    /// R-SUP-01 `stockpile`: neither capped when cut off nor worn by siege.
    pub fn on_stores(&self) -> bool {
        self.stocked || self.stockpile > 0
    }
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// R-MOVE-02: a bridge under construction; ready at the builder side's next phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingBridge {
    pub engineer: UnitId,
    pub side: SideId,
    pub a: Hex,
    pub b: Hex,
}

/// R-COMBAT-06: a vacated hex the attacker may occupy for free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingAdvance {
    pub unit: UnitId,
    pub hex: Hex,
    /// R-MOVE-02: across a canal without a bridge (infantry by boat).
    pub by_boat: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitSetup {
    pub class: String,
    pub side: SideId,
    pub hex: Hex,
    pub strength: u8,
    pub morale_pct: u8,
    /// Hundredths of a star.
    pub exp: u16,
    pub entrenchment: u8,
    /// Starting unit supply; `None` takes the hex supply.
    pub supply: Option<u8>,
    pub hq_rating: Option<u8>,
    pub formation: Option<String>,
    pub nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    pub model: Option<String>,
    /// R-UI-04: the formation's name (a locale key).
    pub name: Option<String>,
    /// R-AIR-01: aircraft based off the map (id of an `OffMapBase`).
    pub offmap_base: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScenarioSetup {
    /// R-SCALE-01; `None` uses the default hex size.
    pub hex_km: Option<f64>,
    /// R-SCALE-01 `supplyDecayAP`; `None` uses the default.
    pub supply_decay_ap: Option<f64>,
    /// R-SCALE-01, R-TURN-02 (`company_scale`): turn clock and range
    /// overrides; empty — the rules' defaults.
    pub scale: crate::scale::ScaleSetup,
    pub seed: u64,
    pub start_turn: u32,
    /// In phase order: the first side moves first (R-TURN-01).
    pub sides: Vec<SideState>,
    /// R-MODE-02: replacements for the explicitly selected difficulty level.
    pub difficulty_overrides: crate::data::DifficultyOverrides,
    pub map: HexMap,
    /// R-MOVE-06: initial control.
    pub control: BTreeMap<Hex, SideId>,
    /// R-SUP-01: base values; owner is the controller of the hex.
    pub sources: Vec<SupplySource>,
    /// R-SUP-01 `stockpile`: isolated owner phases a source holds out on its
    /// stores (sources not listed have none).
    pub stockpiles: BTreeMap<Hex, u8>,
    /// Unit ids are assigned 1, 2, … in this order.
    pub units: Vec<UnitSetup>,
    pub cities: Vec<CityValue>,
    pub scheduled_income: Vec<ScheduledIncome>,
    pub objectives: Vec<Objective>,
    pub key_hexes: Vec<KeyHex>,
    /// R-NM-02: the game ends after this turn (ceasefire date).
    pub last_turn: Option<u32>,
    pub victory: Vec<VictoryThreshold>,
    /// R-EVT-01.
    pub events: Vec<ScenarioEvent>,
    /// R-TECH-02.
    pub tech_boosts: Vec<TechBoost>,
    /// R-MOVE-06: neutral closed territory (by country): ground units do not
    /// enter, supply does not pass; air is not restricted.
    pub neutral: Vec<NeutralZone>,
    /// R-AIR-01: bases off the map.
    pub offmap_bases: Vec<OffMapBase>,
    /// Rule variants switched on or off for this scenario (over `rules.variants`).
    pub variants: BTreeMap<String, bool>,
    /// R-NM-02: per-side sudden death, exits, VP for destroyed enemy steps.
    pub conditions: VictoryConditions,
    /// Stage 4b: nations of hexes, closed borders (R-MOVE-06), decisions (R-EVT-02).
    pub war: WarSetup,
}

impl ScenarioSetup {
    pub(crate) fn validate_difficulty(&self, data: &GameData) -> Result<(), RuleError> {
        self.difficulty_overrides.validate(
            &data.rules.difficulty,
            |id| self.sides.iter().any(|side| side.id == SideId(id)),
            data.rules.experience.max / 100,
        )
    }
}

/// R-NM-02 (designer decision 2026-11-27): the scenario's victory conditions
/// beyond objectives and NM.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VictoryConditions {
    /// Sudden-death NM threshold per side; `None` — the side never breaks;
    /// a side not listed uses `national_morale.sudden_death_pct`.
    pub sudden_death: BTreeMap<SideId, Option<u8>>,
    /// Exit hexes: steps of `side` entering an open one leave the map for VP.
    pub exits: Vec<ExitZone>,
    /// VP to a side for the steps its enemies have lost.
    pub vp_per_enemy_step: BTreeMap<SideId, StepVp>,
    /// VP to a side for its hex supply at a hex («коридор снабжения»).
    #[serde(default)]
    pub supply_vp: Vec<SupplyVp>,
}

/// R-NM-02 «коридор снабжения»: `side` gets `vp` while its
/// hex supply (R-SUP-02) at `hex` is at least `min_supply`; counted with the
/// other VP, so it decides at the end by date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplyVp {
    pub side: SideId,
    pub hex: Hex,
    pub min_supply: u8,
    pub vp: i32,
}

/// R-NM-02 «очки за шаги противника»: `vp` for every `per_steps` enemy steps
/// lost (whole groups only; `per_steps` 2 and `vp` 1 is half a point a step).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepVp {
    pub vp: i32,
    pub per_steps: u32,
}

impl StepVp {
    /// VP for `lost` enemy steps.
    pub fn for_steps(self, lost: u32) -> i32 {
        let groups = lost / self.per_steps.max(1);
        self.vp
            .saturating_mul(i32::try_from(groups).unwrap_or(i32::MAX))
    }

    /// VP per step on average (for the AI's estimates).
    pub fn per_step(self) -> f64 {
        f64::from(self.vp) / f64::from(self.per_steps.max(1))
    }
}

/// R-NM-02 «выход»: hexes through which `side` takes its units off the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitZone {
    pub side: SideId,
    pub hexes: Vec<Hex>,
    /// VP per strength step that exits.
    pub vp_per_step: i32,
    /// Closed exits give nothing until an event opens them (R-EVT-01).
    pub open: bool,
}

/// R-MOVE-06: a neutral country's hexes in a scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeutralZone {
    pub id: String,
    pub hexes: Vec<Hex>,
}

/// AP rules in half-points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ApParams {
    zoc_exit: u32,
    attack: u32,
    exploit_min: u32,
    night_penalty: u32,
    low_supply_penalty: u32,
    /// R-UNIT-02 variant `zero_supply_ap`; equals `low_supply_penalty` when off.
    zero_supply_penalty: u32,
    min: u32,
    /// R-MOVE-07: extra cost of a ZOC hex in a breakthrough.
    breakthrough_zoc: u32,
    /// R-MOVE-07: ZOC units that stop a breakthrough.
    breakthrough_stop: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameState {
    data: Arc<GameData>,
    /// R-MODE-01: per-side last contacts, reconstructed by replay.
    contacts: BTreeMap<SideId, BTreeMap<UnitId, Contact>>,
    /// Remembered positions in an isolated planning estimate, never in the live game.
    estimated_ghosts: BTreeSet<UnitId>,
    /// `rules.variants` with the scenario's overrides.
    variants: Variants,
    /// Loss draws: binomial in the game; `sim` may switch it (П10).
    variance: crate::combat::Variance,
    hex_km: f64,
    /// R-TURN-02: turn length and time of day.
    clock: crate::time::TurnClock,
    supply_params: SupplyParams,
    ap: ApParams,
    map: HexMap,
    control: BTreeMap<Hex, SideId>,
    sources: BTreeMap<Hex, SourceState>,
    sides: Vec<SideState>,
    active: usize,
    turn: u32,
    units: BTreeMap<UnitId, Unit>,
    /// R-AIR-01: aircraft, apart from ground units.
    air: BTreeMap<UnitId, AirUnit>,
    naval: BTreeMap<UnitId, naval::Vessel>,
    blockaded_ports: BTreeMap<Hex, SideId>,
    distant_blockades: BTreeMap<(SideId, String), naval::DistantBlockade>,
    offmap_bases: Vec<OffMapBase>,
    next_unit_id: u32,
    cities: Vec<CityValue>,
    scheduled_income: Vec<ScheduledIncome>,
    arrivals: Vec<Arrival>,
    objectives: Vec<Objective>,
    objective_holders: BTreeMap<Hex, Option<SideId>>,
    /// R-EVT-01 `control_changed`: objectives that changed owner in the phase
    /// that just ended — (owner before, owner after), set at its end.
    objective_changes: BTreeMap<Hex, (Option<SideId>, Option<SideId>)>,
    /// R-ECO-01 `objective_income_mod`: objective income modifiers in force.
    income_mods: BTreeMap<Hex, IncomeMod>,
    key_hexes: Vec<KeyHex>,
    last_turn: Option<u32>,
    victory: Vec<VictoryThreshold>,
    outcome: Option<Outcome>,
    events: Vec<ScenarioEvent>,
    fired_events: BTreeSet<String>,
    /// R-UI-07: `window_group`s of events that have fired (their «first firing» is used).
    fired_groups: BTreeSet<String>,
    tech_boosts: Vec<TechBoost>,
    /// R-TECH-02: tech levels at the start of the scenario (the cap base).
    start_tech: BTreeMap<SideId, TechLevels>,
    bought_boosts: BTreeSet<String>,
    pending_boosts: Vec<PendingBoost>,
    pending_bridges: Vec<PendingBridge>,
    fort_work: BTreeMap<Hex, fortify::FortWork>,
    forts: BTreeSet<Hex>,
    pending_combats: Vec<PendingCombat>,
    next_combat_id: u32,
    pending_advance: Option<PendingAdvance>,
    rng: Pcg32,
    /// R-NM-02: victory conditions; exit zones open and close here.
    conditions: VictoryConditions,
    /// R-NM-02: VP earned by steps that left through exits, per side.
    exited_vp: BTreeMap<SideId, i32>,
    /// R-MOVE-06: nation of each tagged hex (map `nation_legend`).
    nation_hexes: BTreeMap<Hex, String>,
    /// R-MOVE-05 variant `transfer_own_nation`: nations with tagged hexes.
    tagged_nations: BTreeSet<String>,
    /// Nations of the scenario and their sides.
    nation_sides: BTreeMap<String, SideId>,
    /// R-EVT-01 `nation_ceasefire`: nations out of the war.
    ceasefires: BTreeMap<String, NationCeasefire>,
    /// R-EVT-01: hexes whose owner never changes again (ceasefire).
    locked_control: BTreeSet<Hex>,
    /// R-MOVE-06: closed borders; `open_border` opens them.
    closed_borders: Vec<ClosedBorder>,
    /// R-EVT-02.
    decisions: Vec<Decision>,
    taken_decisions: BTreeSet<String>,
    /// R-EVT-01 `nation_losses`: steps lost per nation.
    nation_steps_lost: BTreeMap<String, u32>,
}

fn invalid(msg: impl Into<String>) -> RuleError {
    RuleError::InvalidData(msg.into())
}

impl GameState {
    /// Builds the state and runs the start of the first phase.
    pub fn new(data: Arc<GameData>, setup: ScenarioSetup) -> Result<(Self, Vec<Event>), RuleError> {
        setup.validate_difficulty(&data)?;
        let hex_km = setup.hex_km.unwrap_or(data.rules.scale.default_hex_km);
        if hex_km <= 0.0 {
            return Err(invalid("hex_km must be > 0"));
        }
        // R-SCALE-01: the scenario's ranges replace those of the data files.
        let data = if setup.scale.ranges.is_empty() {
            data
        } else {
            Arc::new(setup.scale.ranges.apply(&data)?)
        };
        for (_, rank) in setup.map.rivers() {
            data.terrain.river(rank)?;
        }
        if setup.map.rails().next().is_some() && data.terrain.rail_ap_halves.is_none() {
            return Err(invalid("missing rail_ap rule"));
        }
        let clock =
            crate::time::TurnClock::new(&data.rules.time, &setup.scale.time, setup.start_turn)?;
        let variants = data.rules.variants.with_overrides(&setup.variants)?;
        let mut supply_params =
            SupplyParams::for_scale(&data.rules.supply, hex_km, setup.supply_decay_ap)?;
        supply_params.hq_node = variants.hq_supply_node;
        supply_params.hq_bonus_min_strength = variants
            .hq_strength_scaling
            .then_some(data.rules.hq.supply_bonus_min_strength);
        let m = &data.rules.movement;
        let ap = ApParams {
            zero_supply_penalty: ap_to_halves(if variants.zero_supply_ap {
                m.zero_supply_ap_penalty
            } else {
                m.low_supply_ap_penalty
            })?,
            zoc_exit: ap_to_halves(m.zoc_exit_ap)?,
            attack: ap_to_halves(m.attack_ap)?,
            exploit_min: ap_to_halves(m.exploit_min_ap)?,
            night_penalty: ap_to_halves(m.night_ap_penalty)?,
            low_supply_penalty: ap_to_halves(m.low_supply_ap_penalty)?,
            min: ap_to_halves(m.min_ap)?,
            breakthrough_zoc: ap_to_halves(m.breakthrough_zoc_ap)?,
            breakthrough_stop: m.breakthrough_stop_zoc_units,
        };
        if setup.start_turn == 0 {
            return Err(invalid("start_turn must be >= 1"));
        }
        let side_ids: BTreeSet<SideId> = setup.sides.iter().map(|s| s.id).collect();
        if setup.sides.len() < 2 || side_ids.len() != setup.sides.len() {
            return Err(invalid("need at least two sides with distinct ids"));
        }
        for s in &setup.sides {
            if !(MIN_INCOME_BONUS_PCT..=MAX_INCOME_BONUS_PCT).contains(&s.income_bonus_pct) {
                return Err(invalid(format!(
                    "income_bonus_pct {} of side {} is outside {MIN_INCOME_BONUS_PCT}..={MAX_INCOME_BONUS_PCT}",
                    s.income_bonus_pct, s.id.0
                )));
            }
            for class in &s.night_combat {
                data.units.get(class)?;
            }
        }

        let mut sources = BTreeMap::new();
        for s in &setup.sources {
            if setup.map.cell(s.hex).is_none() || s.value > supply_params.max {
                return Err(invalid(format!("bad supply source at {:?}", s.hex)));
            }
            sources.insert(
                s.hex,
                SourceState {
                    base: s.value,
                    current: s.value,
                    stockpile: setup.stockpiles.get(&s.hex).copied().unwrap_or(0),
                    stocked: false,
                },
            );
        }

        if let Some(h) = setup.stockpiles.keys().find(|h| !sources.contains_key(h)) {
            return Err(invalid(format!(
                "stockpile without a supply source at {h:?}"
            )));
        }

        let mut units = BTreeMap::new();
        let mut air = BTreeMap::new();
        let mut naval = BTreeMap::new();
        let mut naval_taken = BTreeSet::new();
        let mut taken = BTreeSet::new();
        let mut supply_overrides = Vec::new();
        for (i, u) in setup.units.iter().enumerate() {
            let class = data.units.get(&u.class)?;
            if class.target_class == crate::data::TargetClass::Air {
                // R-AIR-01: aircraft live apart, on a base.
                let base = match &u.offmap_base {
                    Some(b)
                        if setup
                            .offmap_bases
                            .iter()
                            .any(|x| &x.id == b && x.side == u.side) =>
                    {
                        AirBase::OffMap { id: b.clone() }
                    }
                    Some(b) => {
                        return Err(invalid(format!(
                            "unit {i}: unknown off-map base `{b}` of its side"
                        )))
                    }
                    None => {
                        let own = setup.control.get(&u.hex) == Some(&u.side);
                        let base = setup.map.is_airfield(u.hex)
                            || setup.cities.iter().any(|c| c.hex == u.hex);
                        if !own || !base {
                            return Err(invalid(format!("unit {i}: aircraft need an own city or airfield, or an off-map base")));
                        }
                        AirBase::Hex { hex: u.hex }
                    }
                };
                let id = UnitId(i as u32 + 1);
                air.insert(
                    id,
                    AirUnit {
                        id,
                        class: u.class.clone(),
                        side: u.side,
                        base,
                        strength: u.strength,
                        morale_pct: u.morale_pct.min(100),
                        exp: with_exp_bonus(
                            u.exp,
                            side_exp_bonus(&setup.sides, u.side),
                            data.rules.experience.max,
                        ),
                        readiness_bonus_pct: side_readiness_bonus(&setup.sides, u.side),
                        nation: u.nation.clone(),
                        model: u.model.clone(),
                        name: u.name.clone(),
                        fatigue_pct: 0,
                        sorties: 0,
                        flew: false,
                        rebased: false,
                        intercepted: false,
                        on_ground: false,
                    },
                );
                continue;
            }
            if !side_ids.contains(&u.side) {
                return Err(invalid(format!("unit {i}: unknown side {:?}", u.side)));
            }
            let ship = class.target_class == crate::data::TargetClass::Naval;
            let taken = if ship { &mut naval_taken } else { &mut taken };
            let on_sea = naval::is_sea(&setup.map, u.hex);
            let port =
                setup.map.port(u.hex).is_some() && setup.control.get(&u.hex) == Some(&u.side);
            if setup.map.cell(u.hex).is_none()
                || !taken.insert(u.hex)
                || (ship && !on_sea && !port)
                || (!ship && on_sea)
            {
                return Err(invalid(format!(
                    "unit {i}: hex {:?} off-map or occupied",
                    u.hex
                )));
            }
            if u.strength == 0 {
                return Err(invalid(format!("unit {i}: strength must be > 0")));
            }
            if class.has_tag(crate::data::UnitTag::Hq) != u.hq_rating.is_some() {
                return Err(invalid(format!(
                    "unit {i}: hq_rating is required for HQs only"
                )));
            }
            let id = UnitId(i as u32 + 1);

            let mut unit = Unit::from_setup(id, u, u.hex);
            unit.exp = with_exp_bonus(
                unit.exp,
                side_exp_bonus(&setup.sides, u.side),
                data.rules.experience.max,
            );
            if ship {
                naval.insert(id, naval::Vessel::new(unit, None));
            } else {
                supply_overrides.push((id, u.supply));
                units.insert(id, unit);
            }
        }

        if setup
            .control
            .keys()
            .any(|&hex| naval::is_sea(&setup.map, hex))
            || setup
                .sources
                .iter()
                .any(|s| naval::is_sea(&setup.map, s.hex))
        {
            return Err(invalid("sea cannot be controlled or produce supply"));
        }
        for (port, _) in setup.map.ports() {
            if !setup
                .map
                .cell(port)
                .is_some_and(|cell| cell.terrain == "city")
                || !port
                    .neighbors()
                    .into_iter()
                    .any(|hex| naval::is_sea(&setup.map, hex))
            {
                return Err(invalid(format!("port at {port:?} requires a coastal city")));
            }
        }
        for c in &setup.cities {
            if setup.map.cell(c.hex).is_none() {
                return Err(invalid(format!("city {:?} is off-map", c.hex)));
            }
        }
        for o in &setup.objectives {
            if setup.map.cell(o.hex).is_none() {
                return Err(invalid(format!("objective {:?} is off-map", o.hex)));
            }
        }
        if setup.last_turn.is_some_and(|t| t < setup.start_turn) {
            return Err(invalid("last_turn is before start_turn"));
        }
        let objective_holders = setup
            .objectives
            .iter()
            .map(|o| (o.hex, setup.control.get(&o.hex).copied()))
            .collect();
        let start_tech = setup.sides.iter().map(|s| (s.id, s.tech.clone())).collect();
        for b in &setup.tech_boosts {
            if !side_ids.contains(&b.side) {
                return Err(invalid(format!("tech boost `{}`: unknown side", b.id)));
            }
        }
        let nation_sides = scenario_nations(&setup)
            .map_err(|n| invalid(format!("nation `{n}` is on two sides")))?;
        // Ids follow the scenario's unit list, aircraft included.
        let next_unit_id = setup.units.len() as u32 + 1;
        let mut state = Self {
            variance: crate::combat::Variance::default(),
            variants,
            air,
            naval,
            blockaded_ports: BTreeMap::new(),
            distant_blockades: BTreeMap::new(),
            offmap_bases: setup.offmap_bases.clone(),
            data,
            hex_km,
            clock,
            supply_params,
            ap,
            contacts: BTreeMap::new(),
            estimated_ghosts: BTreeSet::new(),
            map: {
                let mut map = setup.map;
                for h in setup.neutral.iter().flat_map(|z| &z.hexes) {
                    map.close(*h);
                }
                map
            },
            control: setup.control,
            sources,
            sides: setup.sides,
            active: 0,
            turn: setup.start_turn,
            units,
            next_unit_id,
            cities: setup.cities,
            scheduled_income: setup.scheduled_income,
            arrivals: Vec::new(),
            objectives: setup.objectives,
            objective_holders,
            objective_changes: BTreeMap::new(),
            income_mods: BTreeMap::new(),
            key_hexes: setup.key_hexes,
            last_turn: setup.last_turn,
            victory: setup.victory,
            outcome: None,
            events: setup.events,
            fired_events: BTreeSet::new(),
            fired_groups: BTreeSet::new(),
            tech_boosts: setup.tech_boosts,
            start_tech,
            bought_boosts: BTreeSet::new(),
            pending_boosts: Vec::new(),
            pending_bridges: Vec::new(),
            fort_work: BTreeMap::new(),
            forts: BTreeSet::new(),
            pending_combats: Vec::new(),
            next_combat_id: 1,
            pending_advance: None,
            rng: Pcg32::new(setup.seed, 0),
            conditions: setup.conditions,
            exited_vp: BTreeMap::new(),
            tagged_nations: setup.war.nation_hexes.values().cloned().collect(),
            nation_hexes: setup.war.nation_hexes,
            nation_sides,
            ceasefires: BTreeMap::new(),
            locked_control: BTreeSet::new(),
            closed_borders: setup.war.closed_borders,
            decisions: setup.war.decisions,
            taken_decisions: BTreeSet::new(),
            nation_steps_lost: BTreeMap::new(),
        };

        // Initial supply and readiness for both sides (defenders need it too).
        let mut hex_supply = BTreeMap::new();
        for side in state.sides.iter().map(|s| s.id) {
            hex_supply.insert(side, state.hex_supply(side)?);
        }
        let data = Arc::clone(&state.data);
        let factors: BTreeMap<SideId, u8> = state
            .sides
            .iter()
            .map(|s| (s.id, state.readiness_morale_factor_pct(s.id)))
            .collect();
        let setup_bonus = state.sides.clone();
        for (id, over) in supply_overrides {
            if let Some(u) = state.units.get_mut(&id) {
                let readiness_morale =
                    nm::scale_morale(u.morale_pct, factors.get(&u.side).copied().unwrap_or(100));
                let from_hex = hex_supply.get(&u.side).map_or(0, |m| m.get(u.hex));
                u.supply = over.unwrap_or(from_hex).min(state.supply_params.max);
                let difficulty = i32::from(side_readiness_bonus(&setup_bonus, u.side));
                u.base_readiness_pct = readiness_pct(
                    &data.rules.readiness,
                    u.supply,
                    readiness_morale,
                    u.exp_stars(),
                    difficulty,
                );
                u.readiness_basis = ReadinessBasis {
                    supply: u.supply,
                    morale_pct: readiness_morale,
                    exp_stars: u.exp_stars(),
                    hq_pct: 0,
                    difficulty_pct: difficulty,
                };
            }
        }
        // R-HQ-02: a side with line units but no HQ gets −10% everywhere.
        let mut events: Vec<Event> = state
            .sides
            .iter()
            .filter(|side| {
                let mine = || state.units.values().filter(|u| u.side == side.id);
                mine().any(|u| u.hq_rating.is_none()) && !mine().any(|u| u.hq_rating.is_some())
            })
            .map(|side| Event::SetupWarning {
                side: side.id,
                warning: SetupWarning::NoHq,
            })
            .collect();
        state.initialize_fleet(&hex_supply)?;
        events.extend(state.start_phase()?);
        state.update_contacts(None, &events);
        Ok((state, events))
    }

    /// Applies a command atomically: on error the state is unchanged.
    pub fn apply(&mut self, command: Command) -> Result<Vec<Event>, RuleError> {
        if self.outcome.is_some() {
            return Err(RuleError::GameOver);
        }
        // Tactical battles: units in a combat waiting for its result are locked,
        // and the phase cannot end until every such combat is resolved.
        if let Some(u) = Self::command_units(&command)
            .into_iter()
            .find(|&u| self.in_combat(u))
        {
            return Err(RuleError::UnitInCombat(u.0));
        }
        if matches!(command, Command::EndPhase) && !self.pending_combats.is_empty() {
            return Err(RuleError::CombatsPending);
        }
        let keeps_pending = matches!(
            command,
            Command::Attack { .. } | Command::Advance { .. } | Command::ResolveCombat { .. }
        );
        let backup = self.clone();
        // R-NM-02: a unit that ends a move, transfer or advance in an open exit leaves.
        let mover = match &command {
            Command::Move { unit, .. }
            | Command::Transfer { unit, .. }
            | Command::Advance { unit } => Some(*unit),
            _ => None,
        };
        let result = match command {
            Command::Move { unit, path } => self.move_unit(unit, &path),
            Command::NavalEmbark { unit, at } => self.naval_embark(unit, at),
            Command::NavalLand { unit, to } => self.naval_land(unit, to),
            Command::NavalMove { unit, path } => self.naval_move(unit, &path),
            Command::NavalBombard { unit, target } => self.naval_bombard(unit, target),
            Command::Attack { unit, target } => self.attack(unit, target),
            Command::Bombard { unit, target } => self.bombard(unit, target),
            Command::Advance { unit } => self.advance(unit),
            Command::Reinforce { unit, steps, elite } => self.reinforce(unit, steps, elite),
            Command::Purchase { class, at } => self.purchase(&class, at),
            Command::Transfer { unit, to } => self.transfer(unit, to),
            Command::PinToHq { unit, hq } => self.pin_to_hq(unit, hq),
            Command::Fortify { unit } => self.fortify(unit),
            Command::BuildBridge { unit, toward } => self.build_bridge(unit, toward),
            Command::BombardBridge { unit, a, b } => self.bombard_bridge(unit, a, b),
            Command::AirStrike { unit, target } => self.air_strike(unit, target),
            Command::AirStrikeSource { unit, hex } => self.air_source_strike(unit, hex),
            Command::AirStrikeAirfield { unit, hex } => self.airfield_strike(unit, hex),
            Command::AirStrikeBridge { unit, a, b } => self.air_bridge_strike(unit, a, b),
            Command::HeliTransfer { unit, to } => self.heli_transfer(unit, to),
            Command::Rebase { unit, base } => self.rebase(unit, base),
            Command::AirGround { unit, on_ground } => self.air_ground(unit, on_ground),
            Command::BuyTechBoost { id } => self.buy_tech_boost(&id),
            Command::TakeDecision { id } => self.take_decision(&id),
            Command::DeclareAttack { unit, target } => self.declare_attack(unit, target),
            Command::ResolveCombat { combat, outcome } => self.resolve_combat(combat, outcome),
            Command::EndPhase => self.end_phase(),
        };
        match result {
            Ok(mut events) => {
                if let Some(id) = mover {
                    self.exit_if_due(id, &mut events);
                }
                if !keeps_pending {
                    self.pending_advance = None;
                }
                self.update_contacts(Some(&backup), &events);
                Ok(events)
            }
            Err(e) => {
                *self = backup;
                Err(e)
            }
        }
    }

    // ------------------------------------------------------------ queries

    pub fn data(&self) -> &GameData {
        &self.data
    }

    /// Balance experiment only (`sim --variance`, П10): how losses are drawn.
    /// The game, the client and saved games never call it.
    pub fn set_variance(&mut self, variance: crate::combat::Variance) {
        self.variance = variance;
    }

    /// Hits of one fire by the current variance; `cap`: the target's strength.
    pub(super) fn hits(&mut self, params: &crate::combat::FireParams, cap: Option<u8>) -> u32 {
        crate::combat::draw_hits(&mut self.rng, params, cap, self.variance)
    }

    /// Rule variants in force (SC alignment, `rules.variants` + scenario).
    pub fn variants(&self) -> Variants {
        self.variants
    }

    /// R-COMBAT-02 variant `attack_strips_entrenchment`: levels an attack or
    /// air strike by a unit of `class` strips from its target — the class's
    /// `strips_entrenchment` (SC п. 11); 0 when the variant is off.
    pub fn attack_entrench_loss(&self, class: &str) -> u8 {
        if self.variants.attack_strips_entrenchment {
            self.data
                .units
                .get(class)
                .map_or(0, |c| c.strips_entrenchment)
        } else {
            0
        }
    }

    pub fn turn(&self) -> u32 {
        self.turn
    }

    pub fn active_side(&self) -> SideId {
        self.sides[self.active].id
    }

    /// R-TURN-02: the current turn is night (the scenario's clock; with the
    /// default 12-hour turn odd turns are day, even turns are night).
    pub fn is_night(&self) -> bool {
        self.clock.at(self.turn).night
    }

    /// R-TURN-02: day, hour and day/night of `turn` — the one source of the
    /// calendar for the AI, the WASM bridge and the client.
    pub fn turn_time(&self, turn: u32) -> crate::time::TurnTime {
        self.clock.at(turn)
    }

    /// R-TURN-02: the scenario's turn clock (turn length, night window).
    pub fn clock(&self) -> &crate::time::TurnClock {
        &self.clock
    }

    /// R-TURN-02: night penalties (−AP, attack ×`night_attack_mult`) apply
    /// to `unit` now: it is night and the unit has neither the class tag
    /// `night_combat` nor its side's scenario `night_combat` for its class.
    pub fn night_penalised(&self, unit: &Unit) -> Result<bool, RuleError> {
        if !self.is_night() || self.class(unit)?.has_tag(crate::data::UnitTag::NightCombat) {
            return Ok(false);
        }
        Ok(!self
            .side_state(unit.side)?
            .night_combat
            .contains(&unit.class))
    }

    pub fn hex_km(&self) -> f64 {
        self.hex_km
    }

    pub fn map(&self) -> &HexMap {
        &self.map
    }

    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.get(&id)
    }

    pub fn units(&self) -> impl Iterator<Item = &Unit> {
        self.units.values()
    }

    pub fn unit_at(&self, hex: Hex) -> Option<&Unit> {
        self.units.values().find(|u| u.hex == hex)
    }

    /// R-MOVE-06.
    pub fn controller(&self, hex: Hex) -> Option<SideId> {
        self.control.get(&hex).copied()
    }

    pub fn source_hexes(&self) -> impl Iterator<Item = Hex> + '_ {
        self.sources.keys().copied()
    }

    pub fn source(&self, hex: Hex) -> Option<SourceState> {
        let mut source = self.sources.get(&hex).copied()?;
        if self.port_blockaded(hex) {
            source.current = source
                .current
                .saturating_sub(self.data.rules.naval.blockade_supply_loss);
        }
        Some(source)
    }

    /// Sides in phase order (R-TURN-01).
    pub fn sides(&self) -> &[SideState] {
        &self.sides
    }

    /// GDD section 16: experience of a unit of `side` appearing now
    /// (reinforcement or purchase) — `exp` plus the side's difficulty stars.
    pub(crate) fn arrival_exp(&self, side: SideId, exp: u16) -> u16 {
        let stars = self.side(side).map_or(0, |s| s.exp_bonus);
        with_exp_bonus(exp, stars, self.data.rules.experience.max)
    }

    pub fn side(&self, side: SideId) -> Option<&SideState> {
        self.sides.iter().find(|s| s.id == side)
    }

    /// R-NM-02: set once the game has ended.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// R-NM-02 / R-EVT-01: current ceasefire turn.
    pub fn last_turn(&self) -> Option<u32> {
        self.last_turn
    }

    /// R-TECH-02: boosts offered by the scenario.
    pub fn tech_boosts(&self) -> &[TechBoost] {
        &self.tech_boosts
    }

    /// R-AI-01 «экономика» (what-if): a copy of the state with `side`'s
    /// `branch` at `level` — forecasts on the boosted values. The state itself
    /// does not change.
    pub fn with_tech_level(
        &self,
        side: SideId,
        branch: crate::tech::TechBranch,
        level: u8,
    ) -> Result<GameState, RuleError> {
        let mut s = self.clone();
        let st = s.side_state_mut(side)?;
        st.tech = st.tech.clone().with(branch, level);
        Ok(s)
    }

    pub fn pending_boosts(&self) -> &[PendingBoost] {
        &self.pending_boosts
    }

    pub fn pending_bridges(&self) -> &[PendingBridge] {
        &self.pending_bridges
    }

    pub fn arrivals(&self) -> &[Arrival] {
        &self.arrivals
    }

    pub fn pending_advance(&self) -> Option<PendingAdvance> {
        self.pending_advance
    }

    /// R-SUP-02 / R-SUP-04: current hex supply map of `side`.
    pub fn hex_supply(&self, side: SideId) -> Result<SupplyMap, RuleError> {
        self.hex_supply_if(side, &[])
    }

    /// R-AI-01 «поиск котлов»: the supply map of `side` if each hex in
    /// `held` were controlled by and occupied with a unit (exerting ZOC) of
    /// the given side — a trial recount, the state does not change.
    pub fn hex_supply_if(
        &self,
        side: SideId,
        held: &[(Hex, SideId)],
    ) -> Result<SupplyMap, RuleError> {
        let (control, occupancy) = self.with_held(held);
        let sources = self.supply_sources(side, &control, &occupancy)?;
        let hqs: Vec<HqPosition> = self
            .units
            .values()
            .filter(|u| u.side == side)
            .filter_map(|u| {
                u.hq_rating.map(|rating| HqPosition {
                    hex: u.hex,
                    rating,
                    strength: u.strength,
                })
            })
            .collect();
        compute_supply(&SupplyInput {
            map: &self.map,
            terrain: &self.data.terrain,
            params: &self.supply_params,
            side,
            sources: &sources,
            occupancy: &occupancy,
            control: &control,
            hqs: &hqs,
        })
    }

    /// R-SUP-02 best supply paths of `side` (cost and predecessor per hex),
    /// from the same sources as [`Self::hex_supply`], without HQ effects.
    pub fn supply_tree(&self, side: SideId) -> Result<SupplyTree, RuleError> {
        self.supply_tree_if(side, &[])
    }

    /// [`Self::supply_tree`] with hypothetical held hexes, as in [`Self::hex_supply_if`].
    pub fn supply_tree_if(
        &self,
        side: SideId,
        held: &[(Hex, SideId)],
    ) -> Result<SupplyTree, RuleError> {
        let (control, occupancy) = self.with_held(held);
        let sources = self.supply_sources(side, &control, &occupancy)?;
        supply_tree(
            &SupplyInput {
                map: &self.map,
                terrain: &self.data.terrain,
                params: &self.supply_params,
                side,
                sources: &sources,
                occupancy: &occupancy,
                control: &control,
                hqs: &[],
            },
            &sources,
            None,
        )
    }

    /// Control and occupancy with hypothetical held hexes.
    fn with_held(
        &self,
        held: &[(Hex, SideId)],
    ) -> (std::borrow::Cow<'_, BTreeMap<Hex, SideId>>, Occupancy) {
        let mut occupancy = self.occupancy();
        if held.is_empty() {
            return (std::borrow::Cow::Borrowed(&self.control), occupancy);
        }
        let mut control = self.control.clone();
        for &(h, side) in held {
            control.insert(h, side);
            occupancy.insert(
                h,
                Occupant {
                    side,
                    exerts_zoc: true,
                    zoc_cut: 0,
                },
            );
        }
        (std::borrow::Cow::Owned(control), occupancy)
    }

    /// R-SUP-01 variant `source_isolation`: hexes a supply path (R-SUP-02,
    /// any cost) reaches from the side's sources of max; `None` when the
    /// variant is off.
    pub(super) fn linked_to_main_sources(
        &self,
        side: SideId,
        control: &BTreeMap<Hex, SideId>,
        occupancy: &Occupancy,
    ) -> Result<Option<BTreeSet<Hex>>, RuleError> {
        Ok(self
            .main_source_tree(side, control, occupancy)?
            .map(|t| t.cost.into_keys().collect::<BTreeSet<Hex>>()))
    }

    /// R-SUP-01 variant `source_isolation`: the supply tree (R-SUP-02, any
    /// cost) from the side's sources of max; `None` when the variant is off.
    fn main_source_tree(
        &self,
        side: SideId,
        control: &BTreeMap<Hex, SideId>,
        occupancy: &Occupancy,
    ) -> Result<Option<SupplyTree>, RuleError> {
        let max = self.supply_params.max;
        Ok(if self.variants.source_isolation {
            let main: Vec<SupplySource> = self
                .sources
                .iter()
                .filter(|(h, s)| control.get(h) == Some(&side) && s.base >= max)
                .filter(|(h, _)| !self.map.is_closed(**h))
                .map(|(&hex, _)| SupplySource { hex, value: max })
                .collect();
            let input = SupplyInput {
                map: &self.map,
                terrain: &self.data.terrain,
                params: &self.supply_params,
                side,
                sources: &main,
                occupancy,
                control,
                hqs: &[],
            };
            Some(supply_tree(&input, &main, None)?)
        } else {
            None
        })
    }

    /// R-SUP-01 variant `source_isolation`, for the AI's siege (stage 4b
    /// step 8.0c): the path (main source first) that links `hex` to the
    /// side's sources of max with hypothetical held hexes; `None` — `hex`
    /// is cut off from them, or the variant is off.
    pub fn main_source_path_if(
        &self,
        side: SideId,
        hex: Hex,
        held: &[(Hex, SideId)],
    ) -> Result<Option<Vec<Hex>>, RuleError> {
        let (control, occupancy) = self.with_held(held);
        Ok(self
            .main_source_tree(side, &control, &occupancy)?
            .filter(|t| t.cost.contains_key(&hex))
            .map(|t| t.path_to(hex)))
    }

    /// R-SUP-01 sources of `side` with their values now (isolation and
    /// `port_enemy_cap` variants applied).
    fn supply_sources(
        &self,
        side: SideId,
        control: &BTreeMap<Hex, SideId>,
        occupancy: &Occupancy,
    ) -> Result<Vec<SupplySource>, RuleError> {
        let max = self.supply_params.max;
        let linked = self.linked_to_main_sources(side, control, occupancy)?;
        let cap = self.data.rules.supply.isolated_source_cap;
        Ok(self
            .sources
            .iter()
            .filter(|(h, _)| control.get(h) == Some(&side))
            // R-EVT-01: a source in a frozen (closed) hex feeds nobody.
            .filter(|(h, _)| !self.map.is_closed(**h))
            .map(|(&hex, s)| {
                // A trial recount that takes a source captures it (R-SUP-01, as `take_hex`).
                let current = if self.control.get(&hex) == control.get(&hex) {
                    s.current
                } else {
                    s.base / self.data.rules.supply.captured_source_divisor
                };
                // R-SUP-01, R-NAV-02 variant `port_enemy_cap`: a port with an
                // enemy ground unit next to it gives at most the isolation cap.
                let port_cut = self.variants.port_enemy_cap
                    && self.map.port(hex).is_some()
                    && hex
                        .neighbors()
                        .iter()
                        .any(|n| occupancy.get(n).is_some_and(|o| o.side != side));
                SupplySource {
                    hex,
                    value: (match &linked {
                        Some(l) if s.base < max && !l.contains(&hex) && !s.on_stores() => {
                            current.min(cap)
                        }
                        _ if port_cut && !s.on_stores() => current.min(cap),
                        _ => current,
                    })
                    .saturating_sub(
                        if self.blockaded_ports.get(&hex) == Some(&side) {
                            self.data.rules.naval.blockade_supply_loss
                        } else {
                            0
                        },
                    ),
                }
            })
            .collect())
    }

    // ------------------------------------------------------------ helpers

    fn class(&self, unit: &Unit) -> Result<&UnitClass, RuleError> {
        self.data.units.get(&unit.class)
    }

    fn side_state_mut(&mut self, side: SideId) -> Result<&mut SideState, RuleError> {
        self.sides
            .iter_mut()
            .find(|s| s.id == side)
            .ok_or_else(|| invalid(format!("unknown side {side:?}")))
    }

    fn side_state(&self, side: SideId) -> Result<&SideState, RuleError> {
        self.sides
            .iter()
            .find(|s| s.id == side)
            .ok_or_else(|| invalid(format!("unknown side {side:?}")))
    }

    fn get_unit(&self, id: UnitId) -> Result<&Unit, RuleError> {
        self.units.get(&id).ok_or(RuleError::UnknownUnit(id.0))
    }

    fn own_unit(&self, id: UnitId) -> Result<&Unit, RuleError> {
        let unit = self.get_unit(id)?;
        if unit.side != self.active_side() {
            return Err(RuleError::NotYourUnit(id.0));
        }
        Ok(unit)
    }

    /// R-MOVE-03: hexes in the ZOC of `side`'s enemies (for the map layer).
    pub fn zoc_against(&self, side: SideId) -> BTreeSet<Hex> {
        crate::movement::enemy_zoc(&self.map, &self.occupancy(), side)
    }

    /// R-NM-01: objective hexes of the scenario.
    pub fn objectives(&self) -> &[Objective] {
        &self.objectives
    }

    /// R-ECO-01: the income modifier in force at an objective, if any.
    pub fn income_mod(&self, hex: Hex) -> Option<IncomeMod> {
        self.income_mods.get(&hex).copied()
    }

    /// Ground units for ZOC and supply (R-MOVE-03: no ZOC at strength below the threshold).
    fn occupancy(&self) -> Occupancy {
        self.occupancy_for(None)
    }

    /// R-MOVE-03: the ZOC a ground unit of `side` meets (for its moves,
    /// retreat, advance and ZOC at the start of the phase).
    pub(super) fn zoc_for(&self, unit: &Unit) -> BTreeSet<Hex> {
        let occupancy = self.occupancy_for(Some((unit.side, unit.nation.as_deref())));
        crate::movement::enemy_zoc(&self.map, &occupancy, unit.side)
    }

    /// Ground units as `mover` `(side, nation)` meets them, or as the side
    /// sees them for supply (`None`). R-MOVE-06 (designer decision
    /// 2026-11-29): ZOC does not act across a closed border, by the fire
    /// predicate — a unit exerts none on a mover across the border
    /// ([`Self::border_between`]) nor onto a hex across it
    /// ([`Self::hex_across_border`]).
    pub(super) fn occupancy_for(&self, mover: Option<(SideId, Option<&str>)>) -> Occupancy {
        let min = self.data.rules.movement.zoc_min_strength;
        let borders = self.closed_borders.iter().any(|c| !c.open);
        // During an amphibious assault only, the attacker is resolved in
        // the ground exchange while still staged at sea.
        let amphibious_board = self.map.ports().next().is_some();
        self.units
            .values()
            .filter(|u| !amphibious_board || !naval::is_sea(&self.map, u.hex))
            .map(|u| {
                let actor = (u.side, u.nation.as_deref());
                // R-EVT-01: units of a nation in ceasefire create no ZOC.
                let exerts = self.data.units.get(&u.class).is_ok_and(|c| c.exerts_zoc)
                    && u.strength >= min
                    && !self.unit_frozen(u)
                    && !(borders && mover.is_some_and(|m| self.border_between(actor, m)));
                let mut zoc_cut = 0u8;
                if borders && exerts {
                    for (i, n) in u.hex.neighbors().into_iter().enumerate() {
                        if self.hex_across_border(actor, n) {
                            zoc_cut |= 1 << i;
                        }
                    }
                }
                (
                    u.hex,
                    Occupant {
                        side: u.side,
                        exerts_zoc: exerts,
                        zoc_cut,
                    },
                )
            })
            .collect()
    }

    /// R-MOVE-06: a ground unit entering a hex takes control of it.
    /// A captured supply source drops to value / divisor (R-SUP-01).
    fn take_hex(
        &mut self,
        hex: Hex,
        side: SideId,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        let from = self.control.get(&hex).copied();
        // R-EVT-01: hexes frozen by a ceasefire keep their owner.
        if from == Some(side) || self.locked_control.contains(&hex) {
            return Ok(());
        }
        self.control.insert(hex, side);
        if let Some(src) = self.sources.get_mut(&hex) {
            src.current = src.base / self.data.rules.supply.captured_source_divisor;
            // R-SUP-01 `stockpile`: the stores are lost with the source.
            src.stockpile = 0;
            src.stocked = false;
        }
        events.push(Event::HexCaptured { hex, side, from });
        if self.variants.fortify {
            self.lose_fortifications(hex, events);
        }
        self.evacuate_port(hex, side, events)
    }

    /// R-NM-01: NM a side loses for a destroyed unit: −2 / −3 encircled, or
    /// with the `nm_by_cost` variant −ceil(price / 40), encircled × 1.5
    /// rounded up (infantry 70 → 2, tanks 105 → 3, encircled tanks → 5).
    pub fn unit_nm_loss(&self, class: &str, encircled: bool) -> u32 {
        let nm = &self.data.rules.national_morale;
        if !self.variants.nm_by_cost {
            return u32::from(if encircled {
                nm.unit_destroyed_encircled
            } else {
                nm.unit_destroyed
            });
        }
        let cost = self.data.units.get(class).map_or(0, |c| c.cost_mpp);
        let base = cost.div_ceil(nm.unit_cost_divisor);
        if encircled {
            (base * nm.encircled_pct).div_ceil(100)
        } else {
            base
        }
    }

    /// Removes units at strength 0. R-NM-01: destruction costs NM, with an
    /// encirclement penalty on land at supply up to `encircled_max_supply`.
    /// R-HQ-02 applies an additional loss for HQs.
    fn remove_destroyed(&mut self, events: &mut Vec<Event>) -> Result<(), RuleError> {
        let dead: Vec<Unit> = self
            .units
            .values()
            .filter(|u| u.strength == 0)
            .cloned()
            .collect();
        if dead.is_empty() {
            return Ok(());
        }
        let mut supply = BTreeMap::new();
        for side in dead.iter().map(|u| u.side).collect::<BTreeSet<_>>() {
            supply.insert(side, self.hex_supply(side)?);
        }
        for unit in dead {
            self.units.remove(&unit.id);
            events.push(Event::UnitDestroyed { unit: unit.id });
            let max = self.data.rules.national_morale.encircled_max_supply;
            let encircled = !naval::is_sea(&self.map, unit.hex)
                && supply
                    .get(&unit.side)
                    .is_none_or(|m| m.get(unit.hex) <= max);
            let loss = self.unit_nm_loss(&unit.class, encircled);
            self.change_nm(
                unit.side,
                -i32::try_from(loss).unwrap_or(i32::MAX),
                NmReason::UnitDestroyed {
                    unit: unit.id,
                    encircled,
                },
                events,
            )?;
            if unit.hq_rating.is_some() {
                self.hq_destroyed(&unit, events)?;
            }
        }
        Ok(())
    }
}
