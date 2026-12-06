//! Serializable commands and events: the basis for replays, AI, undo and online play.

use serde::{Deserialize, Serialize};

use crate::combat::{Exchange, FireParams};
use crate::hex::Hex;
use crate::side::SideId;

use super::UnitId;

/// The only way to change a [`super::GameState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// R-MOVE-01..04: move along `path` (hexes after the start, in order).
    Move { unit: UnitId, path: Vec<Hex> },
    /// R-COMBAT-02, R-MOVE-04: ground attack on an adjacent enemy unit.
    Attack { unit: UnitId, target: UnitId },
    /// R-COMBAT-04: artillery fire at range, no return fire.
    Bombard { unit: UnitId, target: UnitId },
    /// R-COMBAT-06: tank or mech brigade occupies the hex its target vacated.
    Advance { unit: UnitId },
    /// R-ECO-02, R-SUP-03: add steps to a unit that has not acted this phase.
    /// `elite` costs more and keeps experience.
    Reinforce {
        unit: UnitId,
        steps: u8,
        elite: bool,
    },
    /// R-ECO-02, R-ECO-03: buy a unit; it arrives after a delay. `at`: the
    /// arrival source chosen by the buyer (variant `arrival_choice`).
    Purchase {
        class: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Hex>,
    },
    /// R-MOVE-05: strategic transfer by road to `to`; the route is found by the engine.
    Transfer { unit: UnitId, to: Hex },
    /// R-HQ-01: pin a unit to an HQ (`None` removes the pin); applied at the
    /// start of the next own phase.
    PinToHq { unit: UnitId, hq: Option<UnitId> },
    /// R-ENG-01: an idle engineer fortifies its current hex.
    Fortify { unit: UnitId },
    /// R-MOVE-02: an engineer on the bank bridges the canal edge towards `toward`
    /// (also rebuilds a destroyed bridge).
    BuildBridge { unit: UnitId, toward: Hex },
    /// R-MOVE-02, R-COMBAT-04: artillery fires at the bridge on edge `a`–`b`.
    BombardBridge { unit: UnitId, a: Hex, b: Hex },
    /// R-TECH-02: buy a scenario tech boost.
    BuyTechBoost { id: String },
    /// Tactical battles: declare an attack and queue it for a result; the
    /// snapshot for the tactical level comes in `CombatDeclared`.
    DeclareAttack { unit: UnitId, target: UnitId },
    /// Apply a queued combat's result: `outcome` from the tactical level, or
    /// `None` to calculate automatically.
    ResolveCombat {
        combat: u32,
        outcome: Option<crate::tactical::TacticalOutcome>,
    },
    /// R-AIR-02: an aircraft strikes a ground unit (escort and interception automatic).
    AirStrike { unit: UnitId, target: UnitId },
    /// R-AIR-04: by day, instead of moving, a heliborne unit flies to `to`.
    HeliTransfer { unit: UnitId, to: Hex },
    /// R-AIR-05: strike an unoccupied enemy source.
    AirStrikeSource { unit: UnitId, hex: Hex },
    /// R-AIR-02: a strike on enemy aircraft parked at an airfield hex.
    AirStrikeAirfield { unit: UnitId, hex: Hex },
    /// R-AIR-02: a strike on the bridge on edge `a`–`b`.
    AirStrikeBridge { unit: UnitId, a: Hex, b: Hex },
    /// R-AIR-01: move to another own base; takes the whole phase.
    Rebase { unit: UnitId, base: super::AirBase },
    /// R-AIR-01 (SC adaptation): a fighter «on the ground» (`true`) neither
    /// intercepts nor escorts; `false` puts it back on duty.
    AirGround { unit: UnitId, on_ground: bool },
    /// R-EVT-02: take a scenario decision (once per game, own phase, within its window).
    TakeDecision { id: String },
    /// R-NAV-01: navigate through sea hexes and owned ports.
    NavalMove { unit: UnitId, path: Vec<Hex> },
    /// R-NAV-01: bombard a vessel or ground unit on the coast.
    NavalBombard { unit: UnitId, target: UnitId },
    /// R-NAV-04: commit the whole phase to loading on an adjacent sea hex.
    NavalEmbark { unit: UnitId, at: Hex },
    /// R-NAV-04: unload on a beach or assault its ground defender.
    NavalLand { unit: UnitId, to: Hex },
    /// R-TURN-01: end of the active side's phase.
    EndPhase,
}

/// R-NM-01: why national morale changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NmReason {
    ObjectiveLost {
        hex: Hex,
    },
    ObjectiveTaken {
        hex: Hex,
    },
    UnitDestroyed {
        unit: UnitId,
        encircled: bool,
    },
    StepsLost {
        total: u32,
    },
    KeyHexHeld {
        hex: Hex,
    },
    HqDestroyed {
        hq: UnitId,
    },
    /// R-EVT-01.
    ScenarioEvent {
        id: String,
    },
    /// R-EVT-02: the cost of a decision.
    Decision {
        id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VictoryLevel {
    Decisive,
    Victory,
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// R-NM-02: a side's NM fell to the sudden-death threshold.
    SuddenDeath,
    /// R-NM-02: last turn played; decided by victory points.
    Date,
    /// R-NM-02 (stage 4b): a side has no nation left at war (every one in
    /// `nation_ceasefire`); decided by victory points, as by date.
    Ceasefire,
}

/// R-NM-02: result of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// `None` for a draw.
    pub winner: Option<SideId>,
    pub level: VictoryLevel,
    pub reason: EndReason,
    /// Victory points per side: objectives held + NM.
    pub vp: Vec<(SideId, i32)>,
}

/// Scenario problems that do not stop loading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupWarning {
    /// R-HQ-02: line units but no HQ; all of them get the unattached penalty.
    NoHq,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    RollerBridgeDeployed {
        unit: UnitId,
        side: SideId,
        a: Hex,
        b: Hex,
    },
    SourceStruck {
        unit: UnitId,
        hex: Hex,
        impact: super::SourceImpact,
    },
    FortificationStarted {
        unit: UnitId,
        hex: Hex,
    },
    FortificationCompleted {
        unit: UnitId,
        hex: Hex,
    },
    FortificationCancelled {
        unit: UnitId,
        hex: Hex,
    },
    FortificationRemoved {
        hex: Hex,
    },
    NavalEmbarked {
        unit: UnitId,
        from: Hex,
        at: Hex,
    },
    NavalLanded {
        unit: UnitId,
        from: Hex,
        to: Hex,
    },
    NavalLandingRepelled {
        unit: UnitId,
        to: Hex,
    },
    PortBlockadeCharged {
        hex: Hex,
        side: SideId,
        mpp_lost: u32,
    },
    DistantBlockadeCharged {
        id: String,
        side: SideId,
        mpp_lost: u32,
        phases_left: u32,
    },
    NavalMoved {
        unit: UnitId,
        path: Vec<Hex>,
        ap_spent_halves: u32,
    },
    NavalBombarded {
        unit: UnitId,
        target: UnitId,
        params: FireParams,
        losses: u8,
    },
    NavalRebased {
        unit: UnitId,
        from: Hex,
        to: Hex,
    },
    NavalDestroyed {
        unit: UnitId,
    },
    /// Emitted by `GameState::new` only.
    SetupWarning {
        side: SideId,
        warning: SetupWarning,
    },
    PhaseStarted {
        turn: u32,
        side: SideId,
        night: bool,
    },
    /// R-SUP-01: captured source recovers towards its base value.
    SourceRecovered {
        hex: Hex,
        value: u8,
    },
    /// R-SUP-01 `stockpile`: a cut-off source holds out on its stores this
    /// phase; `left` phases of stores remain.
    SourceStockpileUsed {
        hex: Hex,
        left: u8,
    },
    /// R-SUP-01 variant `source_isolation`: a besieged source loses value.
    SourceBesieged {
        hex: Hex,
        value: u8,
    },
    /// Start-of-phase recalculation (R-SUP-02, R-SUP-03, R-UNIT-01, R-UNIT-02).
    UnitRefreshed {
        unit: UnitId,
        supply: u8,
        morale_pct: u8,
        readiness_pct: u8,
        entrenchment: u8,
        ap_halves: u32,
    },
    /// R-SUP-03: steps lost to attrition at supply 0.
    Attrition {
        unit: UnitId,
        steps: u8,
    },
    /// R-SUP-03 variant `pocket_desertion`: steps lost to desertion in a pocket.
    Deserted {
        unit: UnitId,
        steps: u8,
    },
    UnitMoved {
        unit: UnitId,
        path: Vec<Hex>,
        ap_spent_halves: u32,
        /// R-MOVE-02: the last step crossed a canal by boat.
        by_boat: bool,
    },
    /// R-MOVE-06.
    HexCaptured {
        hex: Hex,
        side: SideId,
        from: Option<SideId>,
    },
    CombatResolved {
        attacker: UnitId,
        defender: UnitId,
        exchange: Exchange,
        attacker_losses: u8,
        defender_losses: u8,
        source: crate::tactical::CombatSource,
    },
    /// Tactical battles: a combat waits for its result.
    CombatDeclared {
        combat: u32,
        attacker: UnitId,
        defender: UnitId,
        snapshot: Box<crate::tactical::TacticalScenario>,
    },
    Bombarded {
        unit: UnitId,
        target: UnitId,
        params: FireParams,
        losses: u8,
    },
    /// R-COMBAT-06.
    Retreated {
        unit: UnitId,
        from: Hex,
        to: Hex,
    },
    /// R-COMBAT-06: no retreat hex, extra losses.
    RetreatBlocked {
        unit: UnitId,
        extra_losses: u8,
    },
    UnitDestroyed {
        unit: UnitId,
    },
    Advanced {
        unit: UnitId,
        to: Hex,
        by_boat: bool,
    },
    /// R-ECO-01.
    IncomeReceived {
        side: SideId,
        amount: u32,
        total: u32,
    },
    Reinforced {
        unit: UnitId,
        steps: u8,
        elite: bool,
        cost: u32,
    },
    Purchased {
        side: SideId,
        class: String,
        cost: u32,
        arrives_turn: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Hex>,
    },
    /// R-NM-02: a unit left the map through an open exit.
    UnitExited {
        unit: UnitId,
        hex: Hex,
        steps: u8,
        vp: i32,
    },
    /// R-EVT-01: a scripted withdrawal without losses or exit VP.
    UnitWithdrawn {
        unit: UnitId,
        steps: u8,
    },
    /// R-EVT-01: the exits of `side` opened.
    ExitsOpened {
        side: SideId,
    },
    UnitArrived {
        unit: UnitId,
        class: String,
        hex: Hex,
    },
    /// No free source to arrive in; tried again next own phase.
    ArrivalDelayed {
        side: SideId,
        class: String,
    },
    /// R-HQ-01: attachments of the active side at the start of its phase.
    HqAttached {
        links: Vec<(UnitId, UnitId)>,
    },
    /// R-HQ-02 (its NM loss comes as a `NationalMorale` event).
    HqDestroyed {
        hq: UnitId,
    },
    /// R-NM-01.
    NationalMorale {
        side: SideId,
        change: i32,
        value: u8,
        reason: NmReason,
    },
    /// R-ECO-01 `objective_income_mod`: the objective's income this phase
    /// under a modifier (`base` without it); `phases_left` after this phase.
    ObjectiveIncomeModified {
        hex: Hex,
        side: SideId,
        base: u32,
        income: u32,
        phases_left: u32,
    },
    /// R-NM-01: checked at the end of each phase.
    ObjectiveChanged {
        hex: Hex,
        from: Option<SideId>,
        to: Option<SideId>,
    },
    /// R-NM-02.
    GameOver {
        outcome: Outcome,
    },
    Transferred {
        unit: UnitId,
        path: Vec<Hex>,
        cost: u32,
    },
    Pinned {
        unit: UnitId,
        hq: Option<UnitId>,
    },
    /// R-MOVE-02: work started; the bridge is ready next own phase.
    BridgeStarted {
        unit: UnitId,
        a: Hex,
        b: Hex,
    },
    /// R-MOVE-02: start of the builder's phase; `completed` is false if the
    /// engineer was lost or left the bank.
    BridgeBuilt {
        unit: UnitId,
        a: Hex,
        b: Hex,
        completed: bool,
    },
    BridgeStrike {
        unit: UnitId,
        a: Hex,
        b: Hex,
        chance: f64,
        destroyed: bool,
    },
    /// R-EVT-01 effect `destroy_bridge`: a bridge or ferry blown up.
    BridgeBlown {
        a: Hex,
        b: Hex,
    },
    /// R-EVT-01. R-UI-07: `important` (the event's data flag) events open a
    /// window until clicked — by default only on the `first` firing of this id
    /// in the game (the client's setting «Окна событий»); the window's
    /// «Игровой эффект» line is built from `effects`.
    ScenarioEventFired {
        id: String,
        #[serde(default)]
        important: bool,
        /// The first firing of this event id in the game (a repeatable event fires again).
        #[serde(default)]
        first: bool,
        #[serde(default)]
        effects: Vec<super::events::Effect>,
    },
    MppChanged {
        side: SideId,
        amount: i32,
        total: u32,
    },
    /// R-EVT-01: the ceasefire (last turn) moved.
    CeasefireMoved {
        last_turn: u32,
    },
    /// Localisation key of a message for the players.
    Message {
        key: String,
    },
    /// R-EVT-01: morale of a side's ground units changed by `change` points.
    UnitsMoraleChanged {
        side: SideId,
        change: i32,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// R-EVT-01: entrenchment of a side's ground units changed by `change` levels.
    UnitsEntrenchmentChanged {
        side: SideId,
        change: i32,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// R-AIR-02: air battle of a sortie, both fire at once.
    AirBattle {
        a: UnitId,
        b: UnitId,
        a_losses: u8,
        b_losses: u8,
    },
    /// R-AIR-02: strike on a ground unit and its return fire.
    AirStrike {
        unit: UnitId,
        target: UnitId,
        params: FireParams,
        losses: u8,
        return_params: FireParams,
        return_losses: u8,
    },
    /// R-AIR-02: strike on aircraft at an airfield (losses follow as aircraft events).
    AirfieldStrike {
        unit: UnitId,
        hex: Hex,
        params: FireParams,
    },
    /// R-AIR-03: a covering SAM fired at a sortie's aircraft (or a
    /// heliborne unit, R-AIR-04) before the strike.
    SamFire {
        target: UnitId,
        sam: UnitId,
        params: FireParams,
        losses: u8,
    },
    /// R-AIR-04: a helicopter transfer landed.
    HeliTransferred {
        unit: UnitId,
        from: Hex,
        to: Hex,
    },
    AircraftDestroyed {
        unit: UnitId,
    },
    /// R-MODE-01 (SC adaptation): under fog a move into a hidden enemy
    /// stopped at `at`; `detected` — the enemy units found.
    MoveStopped {
        unit: UnitId,
        at: Hex,
        detected: Vec<UnitId>,
    },
    /// R-AIR-01: a fighter went «on the ground» or back on duty.
    AirGroundSet {
        unit: UnitId,
        on_ground: bool,
    },
    /// R-AIR-01: rebased by order, or forced when the base fell.
    Rebased {
        unit: UnitId,
        base: super::AirBase,
    },
    /// R-EVT-01: readiness of a side's ground units down `pct` points until their next phase.
    UnitsReadinessPenalty {
        side: SideId,
        pct: u8,
        /// R-EVT-01 (stage 4b): only this nation's units; `None` — the whole side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nation: Option<String>,
    },
    /// R-TECH-02.
    TechBoostBought {
        id: String,
        side: SideId,
        cost: u32,
        ready_turn: u32,
    },
    TechAdvanced {
        side: SideId,
        branch: crate::tech::TechBranch,
        level: u8,
        boost: String,
    },
    PhaseEnded {
        turn: u32,
        side: SideId,
    },
    /// R-EVT-01 `nation_ceasefire`: the nation is out of the war; `hexes`
    /// are frozen (closed to ground units and supply, owner kept).
    NationCeasefire {
        nation: String,
        side: SideId,
        hexes: Vec<Hex>,
    },
    /// R-MOVE-06 `open_border`: ground units of `side` may enter `nation`'s hexes.
    BorderOpened {
        side: SideId,
        nation: String,
    },
    /// R-EVT-02: a decision was taken; its cost and effects follow as events.
    DecisionTaken {
        id: String,
        side: SideId,
        cost: super::DecisionCost,
        effects: Vec<super::events::Effect>,
    },
}
