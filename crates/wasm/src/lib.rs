//! Browser bridge. The client passes JSON texts in and gets JSON texts back,
//! so no extra serialization crates are needed. All rules stay in the core.

mod fog;
mod package;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Command, GameState, NewGameOptions, Outcome, UnitId};
use ceasefire_core::hex::{Hex, HexEdge};
use ceasefire_core::map::{BridgeState, RiverRank};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_core::scenario::{
    axial_to_offset, load_map, load_map_objects, load_scenario, validate, validate_map_objects,
    MapObject, ScenarioIssue,
};
use ceasefire_core::side::SideId;
use ceasefire_core::RuleError;
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn js(e: RuleError) -> JsError {
    JsError::new(&e.to_string())
}

#[derive(Serialize)]
struct HexView {
    col: i32,
    row: i32,
    q: i32,
    r: i32,
    terrain: String,
    pass: bool,
    owner: Option<u8>,
}

#[derive(Serialize)]
struct EdgeView {
    a: [i32; 2],
    b: [i32; 2],
}

#[derive(Serialize)]
struct RiverView {
    #[serde(flatten)]
    edge: EdgeView,
    rank: RiverRank,
}

#[derive(Serialize)]
struct BridgeView {
    a: [i32; 2],
    b: [i32; 2],
    state: BridgeState,
}

/// R-MOVE-02: a bridge being built, ready at the builder side's next phase.
#[derive(Serialize)]
struct PendingBridgeView {
    a: [i32; 2],
    b: [i32; 2],
    side: u8,
    engineer: u32,
}

#[derive(Serialize)]
struct UnitView {
    index: usize,
    class: String,
    side: u8,
    col: i32,
    row: i32,
    strength: u8,
    exp: u16,
    hq_rating: Option<u8>,
    nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    model: Option<String>,
}

#[derive(Serialize)]
struct SideView {
    id: u8,
    tech: ceasefire_core::tech::TechLevels,
}

#[derive(Serialize)]
struct ScenarioView {
    hex_km: Option<f64>,
    hexes: Vec<HexView>,
    roads: Vec<EdgeView>,
    /// R-MOVE-01: dirt roads.
    tracks: Vec<EdgeView>,
    canals: Vec<EdgeView>,
    rivers: Vec<RiverView>,
    rails: Vec<EdgeView>,
    bridges: Vec<BridgeView>,
    sides: Vec<SideView>,
    units: Vec<UnitView>,
    /// `validate()` output: `{kind, ...fields}`, hexes in offset coordinates.
    issues: Vec<ScenarioIssue>,
    /// R-MOVE-06: neutral closed territory, offset hexes.
    neutral: Vec<[i32; 2]>,
    /// R-UI-02: pictures on the map (`scenario.json` `map_objects`).
    map_objects: Vec<MapObject>,
    /// Stage 4b: the nation of each tagged hex (map `nations`), offset hexes.
    nation_hexes: Vec<([i32; 2], String)>,
}

fn edge(e: HexEdge) -> EdgeView {
    let (a, b) = e.hexes();
    EdgeView {
        a: axial_to_offset(a),
        b: axial_to_offset(b),
    }
}

/// Static game data loaded once.
#[wasm_bindgen]
pub struct Core {
    data: Arc<GameData>,
}

#[wasm_bindgen]
impl Core {
    #[wasm_bindgen(constructor)]
    pub fn new(rules: &str, terrain: &str, units: &str, tech: &str) -> Result<Core, JsError> {
        let data = GameData::from_json(GameDataJson {
            rules,
            terrain,
            units,
            tech,
        })
        .map_err(js)?;
        Ok(Core {
            data: Arc::new(data),
        })
    }

    /// Everything the map view needs, as JSON. Hexes in offset coordinates.
    #[wasm_bindgen(js_name = scenarioView)]
    pub fn scenario_view(
        &self,
        scenario: &str,
        map: &str,
        events: Option<String>,
        omit_units: Option<bool>,
    ) -> Result<String, JsError> {
        let setup = load_scenario(scenario, map, events.as_deref()).map_err(js)?;
        let mut issues = validate(&self.data, &setup);
        let (hex_map, control) = load_map(map).map_err(js)?;
        let map_objects = load_map_objects(scenario).map_err(js)?;
        issues.extend(validate_map_objects(&hex_map, &map_objects));
        let control: BTreeMap<Hex, u8> = control.into_iter().map(|(h, s)| (h, s.0)).collect();
        let view = ScenarioView {
            hex_km: setup.hex_km,
            hexes: hex_map
                .hexes()
                .filter_map(|h| {
                    hex_map.cell(h).map(|c| {
                        let [col, row] = axial_to_offset(h);
                        HexView {
                            col,
                            row,
                            q: h.q,
                            r: h.r,
                            terrain: c.terrain.clone(),
                            pass: c.pass,
                            owner: control.get(&h).copied(),
                        }
                    })
                })
                .collect(),
            roads: hex_map.roads().map(edge).collect(),
            tracks: hex_map.tracks().map(edge).collect(),
            canals: hex_map.canals().map(edge).collect(),
            rivers: hex_map
                .rivers()
                .map(|(e, rank)| RiverView {
                    edge: edge(e),
                    rank,
                })
                .collect(),
            rails: hex_map.rails().map(edge).collect(),
            bridges: hex_map
                .bridges()
                .map(|(e, state)| {
                    let EdgeView { a, b } = edge(e);
                    BridgeView { a, b, state }
                })
                .collect(),
            sides: setup
                .sides
                .iter()
                .map(|s| SideView {
                    id: s.id.0,
                    tech: s.tech.clone(),
                })
                .collect(),
            units: setup
                .units
                .iter()
                .enumerate()
                .filter(|_| omit_units != Some(true))
                .map(|(index, u)| {
                    let [col, row] = axial_to_offset(u.hex);
                    UnitView {
                        index,
                        class: u.class.clone(),
                        side: u.side.0,
                        col,
                        row,
                        strength: u.strength,
                        exp: u.exp,
                        hq_rating: u.hq_rating,
                        nation: u.nation.clone(),
                        model: u.model.clone(),
                    }
                })
                .collect(),
            issues,
            neutral: setup
                .neutral
                .iter()
                .flat_map(|z| z.hexes.iter().map(|&h| axial_to_offset(h)))
                .collect(),
            map_objects,
            nation_hexes: setup
                .war
                .nation_hexes
                .iter()
                .map(|(h, n)| (axial_to_offset(*h), n.clone()))
                .collect(),
        };
        serde_json::to_string(&view).map_err(|e| JsError::new(&e.to_string()))
    }
}

fn to_json<T: Serialize>(v: &T) -> Result<String, JsError> {
    serde_json::to_string(v).map_err(|e| JsError::new(&e.to_string()))
}

#[derive(Serialize)]
struct SideStateView {
    id: u8,
    mpp: u32,
    national_morale_pct: u8,
    tech: ceasefire_core::tech::TechLevels,
    /// R-ECO-01, GDD section 16: difficulty bonus to this side's income, percent.
    income_bonus_pct: i16,
    /// GDD section 16: difficulty — experience stars added to this side's new units.
    exp_bonus: u8,
    /// GDD section 16, R-MODE-01: difficulty — spotting bonus (no effect before fog of war).
    spotting_bonus: u8,
}

#[derive(Serialize)]
struct LiveUnitView {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    fortify_class: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    naval: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    landing_ready: bool,
    id: u32,
    class: String,
    side: u8,
    col: i32,
    row: i32,
    strength: u8,
    readiness_pct: u8,
    morale_pct: u8,
    exp: u16,
    entrenchment: u8,
    supply: u8,
    ap_halves: u32,
    strikes_left: u32,
    can_move: bool,
    acted: bool,
    hq_rating: Option<u8>,
    nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    model: Option<String>,
    formation: Option<String>,
    /// R-UI-04: the formation's name, a locale key.
    name: Option<String>,
    /// R-HQ-01: HQ the unit is attached to (set at the start of its phase).
    attached_hq: Option<u32>,
    /// R-HQ-01: manual pin, applied from the next own phase.
    pinned_hq: Option<u32>,
    /// R-UNIT-01 explanation: phase-start readiness, its inputs, fatigue.
    base_readiness_pct: u8,
    readiness_basis: ceasefire_core::game::ReadinessBasis,
    attacks_made: u32,
    attacks_received: u32,
    crossing_penalty_pct: u8,
    event_penalty_pct: u8,
    /// R-AIR-04: readiness penalty until the unit's next phase.
    landing_penalty_pct: u8,
    naval_landing_penalty_pct: u8,
    terrain: String,
    /// R-SUP-02 now in the unit's hex for its side; 0 = encircled (R-NM-01).
    hex_supply: u8,
    /// R-SUP-03 variant `pocket_desertion`: «под угрозой распада».
    desertion_risk: bool,
    /// R-AIR-03 umbrella radius in hexes (after technology), for SAM units.
    sam_radius_hexes: Option<f64>,
}

#[derive(Serialize)]
struct PortView {
    hex: [i32; 2],
    blockade_income_pct: u8,
    blockaded: bool,
    supply: Option<u8>,
}

#[derive(Serialize)]
struct FortView {
    hex: [i32; 2],
    completed: bool,
    max_entrench: u8,
}

#[derive(Serialize)]
struct SourceView {
    hex: [i32; 2],
    value: u8,
}

#[derive(Serialize)]
struct GameView<'a> {
    turn: u32,
    active_side: u8,
    night: bool,
    /// R-TURN-02: day since the scenario's first date, hour and day/night of
    /// the turn (the core's clock; the client never counts turns per day).
    time: ceasefire_core::time::TurnTime,
    /// R-TURN-02: hours of one turn (12 by default; 6 at company scale).
    turn_hours: u32,
    last_turn: Option<u32>,
    sides: Vec<SideStateView>,
    units: Vec<LiveUnitView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    naval: Vec<LiveUnitView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ports: Vec<PortView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    fortifications: Vec<FortView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sources: Vec<SourceView>,
    control: Vec<([i32; 2], u8)>,
    pending_advance: Option<(u32, [i32; 2])>,
    outcome: Option<&'a Outcome>,
    /// R-MOVE-02: bridge states change in play.
    bridges: Vec<BridgeView>,
    /// R-MOVE-02: bridges being built (the «строится» state on the map).
    pending_bridges: Vec<PendingBridgeView>,
    /// R-MOVE-06: neutral closed territory, offset hexes.
    neutral: Vec<[i32; 2]>,
    /// R-NM-01: objectives and who holds them.
    objectives: Vec<ObjectiveView>,
    /// R-AIR-01: aircraft, airfields and off-map bases.
    air: Vec<AirView>,
    airfields: Vec<[i32; 2]>,
    offmap_bases: Vec<OffMapBaseView>,
    /// R-EVT-01 (stage 4b): nations out of the war and their frozen hexes
    /// («серая вуаль»; not in `neutral`).
    ceasefires: Vec<CeasefireView>,
    /// R-MOVE-06 (stage 4b): borders, open or closed.
    closed_borders: &'a [ceasefire_core::game::ClosedBorder],
    /// R-EVT-02 (stage 4b): decisions and whether they can be taken now.
    decisions: Vec<DecisionView>,
}

#[derive(Serialize)]
struct CeasefireView {
    nation: String,
    side: u8,
    turn: u32,
    hexes: Vec<[i32; 2]>,
}

#[derive(Serialize)]
struct DecisionView {
    id: String,
    side: u8,
    title: String,
    text: String,
    from_turn: u32,
    until_turn: Option<u32>,
    cost: ceasefire_core::game::DecisionCost,
    taken: bool,
    blocked: Option<ceasefire_core::game::DecisionError>,
}

/// An aircraft's base: a hex (offset) or an off-map base id.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum BaseView {
    Hex { hex: [i32; 2] },
    OffMap { id: String },
}

fn base_view(b: &ceasefire_core::game::AirBase) -> BaseView {
    match b {
        ceasefire_core::game::AirBase::Hex { hex } => BaseView::Hex {
            hex: axial_to_offset(*hex),
        },
        ceasefire_core::game::AirBase::OffMap { id } => BaseView::OffMap { id: id.clone() },
    }
}

#[derive(Serialize)]
struct AirView {
    id: u32,
    class: String,
    side: u8,
    base: BaseView,
    strength: u8,
    readiness_pct: u8,
    exp: u16,
    fatigue_pct: u8,
    sorties: u32,
    rebased: bool,
    /// R-AIR-01: ordered «on the ground» — no interception, no escort.
    on_ground: bool,
    /// R-AIR-01: intercepts or escorts, so it can go «on the ground».
    fighter: bool,
    nation: Option<String>,
    /// R-UI-03: optional sprite model id; does not change unit statistics.
    #[serde(default)]
    model: Option<String>,
    name: Option<String>,
    /// Radius of action in hexes (R-SCALE-01).
    radius_hexes: u32,
}

#[derive(Serialize)]
struct OffMapBaseView {
    id: String,
    side: u8,
    edge: ceasefire_core::game::MapEdge,
    distance_km: f64,
}

/// R-AIR-02: what an aircraft can strike now.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum AirTarget {
    Unit { target: u32 },
    Airfield { hex: [i32; 2] },
    Source { hex: [i32; 2] },
    Bridge { a: [i32; 2], b: [i32; 2] },
}

#[derive(Serialize)]
struct ObjectiveView {
    hex: [i32; 2],
    vp: i32,
    nm_value: u8,
    owner: Option<u8>,
    /// R-ECO-01 `objective_income_mod` in force: multiplier and owner phases left.
    income_mod: Option<IncomeModView>,
}

#[derive(Serialize)]
struct IncomeModView {
    mult: f64,
    phases_left: u32,
}

#[derive(Serialize)]
struct Purchasable {
    class: String,
    cost: u32,
    /// Still allowed above the schedule (R-ECO-03).
    left: u32,
    /// Why it cannot be bought now, if so.
    refused: Option<String>,
    /// R-UI-07: «альтернатива» — historically fought elsewhere.
    alt: bool,
}

#[derive(Serialize)]
struct BoostView {
    id: String,
    branch: ceasefire_core::tech::TechBranch,
    cost: u32,
    turns: u32,
    /// Turn the level-up comes, once bought.
    ready_turn: Option<u32>,
    bought: bool,
    refused: Option<String>,
}

#[derive(Serialize)]
struct EconomyView {
    side: u8,
    mpp: u32,
    base_income: u32,
    purchasable: Vec<Purchasable>,
    /// (class, turn, chosen source `[col,row]` if any).
    arrivals: Vec<(String, u32, Option<[i32; 2]>)>,
    /// Variant `arrival_choice`: sources a purchase may arrive at, `[col,row]`
    /// (empty when the variant is off).
    arrival_choices: Vec<[i32; 2]>,
    boosts: Vec<BoostView>,
}

/// R-AIR-04: a hex a heliborne unit can land in, with the SAM fire there (R-AIR-03).
#[derive(Serialize)]
struct HeliTarget {
    hex: [i32; 2],
    /// Expected steps lost to the umbrella over the hex (0 outside umbrellas).
    sam_losses: f64,
}

#[derive(Serialize)]
struct BridgeTarget {
    kind: &'static str,
    a: [i32; 2],
    b: [i32; 2],
}

#[derive(Serialize)]
struct Reach {
    col: i32,
    row: i32,
    cost_halves: u32,
}

#[derive(Serialize)]
struct Target {
    target: u32,
    kind: &'static str,
}

/// A running game (hotseat): the client calls commands and re-reads `state()`.
/// Every accepted command goes to a log: with the deterministic core the log
/// replays the game exactly (saves). R-UI-05 undo takes back the last
/// movements (moves and strategic transfers) while nothing else has happened
/// since: any other command — a combat, the end of a phase, but also
/// reinforcement or purchases — clears it.
#[wasm_bindgen]
pub struct Game {
    state: GameState,
    observer: Option<SideId>,
    pending_ai: Option<Command>,
    replay_only: bool,
    log: Vec<Command>,
    undo: Vec<(GameState, usize)>,
    /// R-AI-01: the computer opponent, once `setAi` gave it weights and hints.
    ai: Option<ceasefire_ai::AiV1>,
    /// R-AI-01: which player `setAi` chose (`v1` or `v2`).
    ai_player: Option<String>,
    /// R-TUT-02: the lesson's step tracker, once `setTutorial` gave the steps.
    tutorial: Option<ceasefire_tutorial::Tracker>,
}

/// R-UI-05: only movement can be taken back.
fn undoable(c: &Command) -> bool {
    matches!(
        c,
        Command::Move { .. } | Command::Transfer { .. } | Command::NavalMove { .. }
    )
}

/// T-RES-05: margins M of the reference AI-vs-AI runs of a tactical battle
/// (`tactical` — `data/tactical.json`, `input` — a battle input JSON), seeds
/// derived from `seed`. For the mobile client (T2) and the T1 timing check.
#[wasm_bindgen(js_name = tacticalReferenceMargins)]
pub fn tactical_reference_margins(
    core: &Core,
    tactical: &str,
    input: &str,
    seed: u32,
) -> Result<String, JsError> {
    let rules = Arc::new(
        ceasefire_tactical::TacRules::from_json(tactical)
            .map_err(|e| JsError::new(&e.to_string()))?,
    );
    let input: ceasefire_tactical::BattleInput =
        serde_json::from_str(input).map_err(|e| JsError::new(&e.to_string()))?;
    let m = ceasefire_ai::tactical::reference_margins(
        &rules,
        &core.data,
        &input,
        u64::from(seed),
        ceasefire_tactical::TurnMode::default(),
    )
    .map_err(|e| JsError::new(&e.to_string()))?;
    to_json(&m)
}

#[wasm_bindgen]
impl Game {
    #[wasm_bindgen(constructor)]
    pub fn new(
        core: &Core,
        scenario: &str,
        map: &str,
        events: Option<String>,
        options: Option<String>,
    ) -> Result<Game, JsError> {
        let mut setup = load_scenario(scenario, map, events.as_deref()).map_err(js)?;
        // R-ECO-01, GDD section 16: new-game options (difficulty), `NewGameOptions` JSON.
        if let Some(o) = options.as_deref().filter(|o| !o.trim().is_empty()) {
            let o: NewGameOptions =
                serde_json::from_str(o).map_err(|e| JsError::new(&e.to_string()))?;
            o.apply(&mut setup).map_err(js)?;
        }
        let (state, _) = GameState::new(Arc::clone(&core.data), setup).map_err(js)?;
        Ok(Game {
            state,
            observer: None,
            pending_ai: None,
            replay_only: false,
            log: Vec::new(),
            undo: Vec::new(),
            ai: None,
            ai_player: None,
            tutorial: None,
        })
    }

    /// R-TUT-02: a lesson (`tutorial.json`); from now on every command's
    /// events go to its step tracker. Returns the status (`tutorialStatus`).
    #[wasm_bindgen(js_name = setTutorial)]
    pub fn set_tutorial(&mut self, lesson: &str) -> Result<String, JsError> {
        let l = ceasefire_tutorial::Lesson::from_json(lesson).map_err(|e| JsError::new(&e))?;
        l.check(&self.state).map_err(|e| JsError::new(&e))?;
        self.tutorial = Some(ceasefire_tutorial::Tracker::new(l, &self.state));
        self.tutorial_status()
    }

    /// R-TUT-03: the lesson window's data — step index and total, text key,
    /// hex to pulse `[col,row]`, interface id to light, failure text key,
    /// finished. Checks the step again first (an undo may have changed the state).
    #[wasm_bindgen(js_name = tutorialStatus)]
    pub fn tutorial_status(&mut self) -> Result<String, JsError> {
        let t = self
            .tutorial
            .as_mut()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        t.evaluate(&self.state);
        to_json(&t.status(&self.state))
    }

    /// R-TUT-02: the client's facts now (`{layers, selected, forecast}`); returns the status.
    #[wasm_bindgen(js_name = tutorialFacts)]
    pub fn tutorial_facts(&mut self, facts: &str) -> Result<String, JsError> {
        let f: ceasefire_tutorial::ClientFacts =
            serde_json::from_str(facts).map_err(|e| JsError::new(&e.to_string()))?;
        let t = self
            .tutorial
            .as_mut()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        t.set_facts(&self.state, f);
        to_json(&t.status(&self.state))
    }

    /// R-TUT-03 «Пропустить шаг»; returns the status.
    #[wasm_bindgen(js_name = tutorialSkip)]
    pub fn tutorial_skip(&mut self) -> Result<String, JsError> {
        let t = self
            .tutorial
            .as_mut()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        t.skip(&self.state);
        to_json(&t.status(&self.state))
    }

    /// R-ACAD-02: the hint mode (`"guided"`, `"assisted"`, `"independent"`);
    /// returns the status.
    #[wasm_bindgen(js_name = tutorialMode)]
    pub fn tutorial_mode(&mut self, mode: &str) -> Result<String, JsError> {
        let m: ceasefire_tutorial::HintMode = serde_json::from_value(serde_json::Value::from(mode))
            .map_err(|e| JsError::new(&e.to_string()))?;
        let t = self
            .tutorial
            .as_mut()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        t.set_mode(m);
        to_json(&t.status(&self.state))
    }

    /// R-ACAD-05: a resumed lesson goes on from step `index`; returns the status.
    #[wasm_bindgen(js_name = tutorialResume)]
    pub fn tutorial_resume(&mut self, index: u32) -> Result<String, JsError> {
        let t = self
            .tutorial
            .as_mut()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        t.resume(&self.state, index as usize);
        to_json(&t.status(&self.state))
    }

    /// R-ACAD-04: the lesson's result so far (`LessonResult`).
    #[wasm_bindgen(js_name = tutorialResult)]
    pub fn tutorial_result(&self) -> Result<String, JsError> {
        let t = self
            .tutorial
            .as_ref()
            .ok_or_else(|| JsError::new("setTutorial first"))?;
        to_json(&t.result(&self.state))
    }

    /// R-ACAD-02: the lesson opponent's next command (JSON, not applied), or
    /// `null` in the player's phase.
    #[wasm_bindgen(js_name = tutorialOpponent)]
    pub fn tutorial_opponent(&self) -> Result<String, JsError> {
        let cmd = self
            .tutorial
            .as_ref()
            .and_then(|t| ceasefire_tutorial::opponent_command(t.lesson(), &self.state));
        to_json(&cmd)
    }

    /// R-AI-01: the AI's weights (`data/ai.json`), the scenario's hints
    /// (`scenario.json` → `ai`) and the game's AI seed (the per-game spread of
    /// the weights; kept in the save so a resumed game plays on the same).
    /// `player`: `v2` (default since 2026-12-01, the balance reference) — `ai.json`
    /// with its section `players.v2` laid over — or `v1` (academy lessons,
    /// comparisons with `?ai=v1`).
    #[wasm_bindgen(js_name = setAi)]
    pub fn set_ai(
        &mut self,
        params: &str,
        scenario: &str,
        seed: u32,
        player: Option<String>,
    ) -> Result<(), JsError> {
        let player = player.unwrap_or_else(|| "v2".to_owned());
        let params =
            ceasefire_ai::AiParams::for_player(params, &player).map_err(|e| JsError::new(&e))?;
        let hints =
            ceasefire_ai::AiHints::from_scenario_json(scenario).map_err(|e| JsError::new(&e))?;
        self.ai = Some(ceasefire_ai::AiV1::new(params, hints, u64::from(seed)));
        self.ai_player = Some(player);
        Ok(())
    }

    /// R-AI-01: the player `setAi` chose (`v1` or `v2`); `undefined` before it.
    #[wasm_bindgen(js_name = aiPlayer)]
    pub fn ai_player(&self) -> Option<String> {
        self.ai_player.clone()
    }

    /// R-AI-01: the AI's next command for the active side (JSON), not applied.
    #[wasm_bindgen(js_name = aiNext)]
    pub fn ai_next(&mut self) -> Result<String, JsError> {
        let ai = self
            .ai
            .as_mut()
            .ok_or_else(|| JsError::new("setAi first"))?;
        let cmd = ai.next(&self.state);
        if self.state.variants().fog {
            self.pending_ai = Some(cmd);
            return Ok(r#"{"type":"fog_ai"}"#.into());
        }
        serde_json::to_string(&cmd).map_err(|e| JsError::new(&e.to_string()))
    }

    /// R-AI-01 layer «Намерения ИИ»: the AI's last phase plan — pocket
    /// operations (chokepoints `[col,row]`, V, cut units), units sent to
    /// chokepoints, units holding them, units pinning. `null` before any plan.
    #[wasm_bindgen(js_name = aiPlan)]
    pub fn ai_plan(&self) -> Result<String, JsError> {
        if self.state.variants().fog {
            return Ok("null".into());
        }
        let Some(p) = self.ai.as_ref().and_then(|a| a.last_plan()) else {
            return Ok("null".into());
        };
        let cell = |h: &ceasefire_core::hex::Hex| axial_to_offset(*h);
        to_json(&serde_json::json!({
            "pockets": p.pockets.iter().map(|q| serde_json::json!({
                "hexes": q.hexes.iter().map(cell).collect::<Vec<_>>(),
                "value": q.value,
                "cut": q.cut.iter().map(|id| id.0).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "envelop": p.envelop.iter().map(|(id, h)| (id.0, cell(h))).collect::<Vec<_>>(),
            "hold": p.hold.iter().map(|id| id.0).collect::<Vec<_>>(),
            "pin": p.pin.iter().map(|(id, h)| (id.0, cell(h))).collect::<Vec<_>>(),
            "guard": p.guard.iter().map(|(id, h)| (id.0, cell(h))).collect::<Vec<_>>(),
            "withdraw": p.withdraw.iter().map(|(id, h)| (id.0, cell(h))).collect::<Vec<_>>(),
        }))
    }

    /// R-AI-02: the AI's command budget per phase.
    #[wasm_bindgen(js_name = aiMaxCommands)]
    pub fn ai_max_commands(&self) -> u32 {
        self.ai.as_ref().map_or(0, |a| a.max_commands())
    }

    /// Replays a saved command log (`commands()` JSON) on the scenario, with
    /// the game's new-game options (as in `new`).
    pub fn replay(
        core: &Core,
        scenario: &str,
        map: &str,
        events: Option<String>,
        commands: &str,
        options: Option<String>,
    ) -> Result<Game, JsError> {
        let mut g = Game::new(core, scenario, map, events, options)?;
        if g.state.variants().fog {
            let list: Vec<serde_json::Value> =
                serde_json::from_str(commands).map_err(|e| JsError::new(&e.to_string()))?;
            for entry in &list {
                let command = fog::unpack(entry)?;
                g.state.apply(command.clone()).map_err(js)?;
                g.log.push(command);
            }
        } else {
            let list: Vec<Command> =
                serde_json::from_str(commands).map_err(|e| JsError::new(&e.to_string()))?;
            for c in list {
                g.run(c)?;
            }
        }
        g.undo.clear();
        Ok(g)
    }

    /// The accepted commands so far, as JSON (for saves).
    pub fn commands(&self) -> Result<String, JsError> {
        if self.state.variants().fog {
            let packed = self
                .log
                .iter()
                .map(fog::pack)
                .collect::<Result<Vec<_>, _>>()?;
            return to_json(&packed);
        }
        to_json(&self.log)
    }

    /// R-UI-05: the index used by the client to mark a phase in the save log.
    #[wasm_bindgen(js_name = commandCount)]
    pub fn command_count(&self) -> usize {
        self.log.len()
    }

    /// R-UI-05: an isolated copy of the position for replay, without AI or undo history.
    #[wasm_bindgen(js_name = forkReplay)]
    pub fn fork_replay(&self) -> Game {
        Game {
            state: self.state.clone(),
            observer: self.observer,
            pending_ai: None,
            replay_only: true,
            log: Vec::new(),
            undo: Vec::new(),
            ai: None,
            ai_player: None,
            tutorial: None,
        }
    }

    /// R-MODE-01: pin the viewer for AI games and replay. Hotseat follows the active side.
    #[wasm_bindgen(js_name = setObserver)]
    pub fn set_observer(&mut self, side: Option<u8>) {
        self.observer = side
            .filter(|id| self.state.side(SideId(*id)).is_some())
            .map(SideId);
    }

    /// R-TURN-02: day, hour and day/night of any `turn` as JSON
    /// (`{day, hour, night}`) — the calendar of the reports and windows.
    #[wasm_bindgen(js_name = turnTime)]
    pub fn turn_time(&self, turn: u32) -> Result<String, JsError> {
        to_json(&self.state.turn_time(turn))
    }

    /// R-UI-05: whether the last command can be taken back.
    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// R-UI-05: takes back the last undoable command; false if none.
    #[wasm_bindgen(js_name = undoLast)]
    pub fn undo_last(&mut self) -> bool {
        match self.undo.pop() {
            Some((state, len)) => {
                self.state = state;
                self.log.truncate(len);
                true
            }
            None => false,
        }
    }

    /// Turn, sides, units and outcome as JSON (offset coordinates).
    pub fn state(&self) -> Result<String, JsError> {
        let s = &self.state;
        let mut supply = BTreeMap::new();
        for side in [
            ceasefire_core::side::SideId(0),
            ceasefire_core::side::SideId(1),
        ] {
            if s.side(side).is_some() && (!s.variants().fog || side == self.viewer()) {
                supply.insert(side, self.estimated().hex_supply(side).map_err(js)?);
            }
        }
        let rules = &s.data().rules.readiness;
        let sides = [
            ceasefire_core::side::SideId(0),
            ceasefire_core::side::SideId(1),
        ];
        let (naval, units): (Vec<LiveUnitView>, Vec<LiveUnitView>) = s
            .units()
            .chain(s.naval_units())
            .map(|u| {
                let [col, row] = axial_to_offset(u.hex);
                let naval = s.naval_unit(u.id).map(|_| {
                    if s.naval_transported(u.id) {
                        "transport"
                    } else {
                        "ship"
                    }
                });
                LiveUnitView {
                    fortify_class: naval.is_none()
                        && s.variants().fortify
                        && s.data()
                            .units
                            .get(&u.class)
                            .is_ok_and(|class| class.can_fortify),
                    naval,
                    landing_ready: naval == Some("transport")
                        && s.landing_targets(u.id)
                            .is_ok_and(|targets| !targets.is_empty()),
                    id: u.id.0,
                    class: u.class.clone(),
                    side: u.side.0,
                    col,
                    row,
                    strength: u.strength,
                    readiness_pct: u.readiness_pct(rules),
                    morale_pct: u.morale_pct,
                    exp: u.exp,
                    entrenchment: u.entrenchment,
                    supply: u.supply,
                    ap_halves: u.ap_halves,
                    strikes_left: u.strikes_left,
                    can_move: u.can_move,
                    acted: u.acted,
                    hq_rating: u.hq_rating,
                    nation: u.nation.clone(),
                    model: u.model.clone(),
                    formation: u.formation.clone(),
                    name: u.name.clone(),
                    attached_hq: u.attached_hq.map(|h| h.0),
                    pinned_hq: u.pinned_hq.map(|h| h.0),
                    base_readiness_pct: u.base_readiness_pct,
                    readiness_basis: u.readiness_basis,
                    attacks_made: u.attacks_made,
                    attacks_received: u.attacks_received,
                    crossing_penalty_pct: u.crossing_penalty_pct,
                    event_penalty_pct: u.event_penalty_pct,
                    landing_penalty_pct: u.landing_penalty_pct,
                    naval_landing_penalty_pct: u.naval_landing_penalty_pct,
                    terrain: s
                        .map()
                        .cell(u.hex)
                        .map(|c| c.terrain.clone())
                        .unwrap_or_default(),
                    hex_supply: if naval.is_some() {
                        u.supply
                    } else {
                        supply.get(&u.side).map_or(0, |m| m.get(u.hex))
                    },
                    desertion_risk: s.desertion_risk(u.id),
                    // R-AIR-03, R-SCALE-01: km → hexes as the rules count them.
                    sam_radius_hexes: s.sam_radius_hexes(u).map(f64::from),
                }
            })
            .partition(|u| u.naval.is_some());
        let view = GameView {
            turn: s.turn(),
            active_side: s.active_side().0,
            night: s.is_night(),
            time: s.turn_time(s.turn()),
            turn_hours: s.clock().turn_hours,
            last_turn: s.last_turn(),
            sides: sides
                .iter()
                .filter_map(|&id| s.side(id))
                .map(|side| SideStateView {
                    id: side.id.0,
                    mpp: side.mpp,
                    national_morale_pct: side.national_morale_pct,
                    tech: side.tech.clone(),
                    income_bonus_pct: side.income_bonus_pct,
                    exp_bonus: side.exp_bonus,
                    spotting_bonus: side.spotting_bonus,
                })
                .collect(),
            units,
            naval,
            ports: s
                .map()
                .ports()
                .map(|(hex, _)| PortView {
                    hex: axial_to_offset(hex),
                    blockade_income_pct: s.data().rules.naval.blockade_income_pct,
                    blockaded: s.port_blockaded(hex),
                    supply: s.source(hex).map(|src| src.current),
                })
                .collect(),
            fortifications: s
                .fortifications()
                .map(|(hex, completed)| {
                    Ok(FortView {
                        hex: axial_to_offset(hex),
                        completed,
                        max_entrench: s.entrenchment_cap(hex)?,
                    })
                })
                .collect::<Result<Vec<_>, RuleError>>()
                .map_err(js)?,
            sources: if s.variants().source_strike {
                s.source_hexes()
                    .filter_map(|hex| {
                        s.source(hex).map(|src| SourceView {
                            hex: axial_to_offset(hex),
                            value: src.current,
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            },
            control: s
                .map()
                .hexes()
                .filter_map(|h| s.controller(h).map(|side| (axial_to_offset(h), side.0)))
                .collect(),
            pending_advance: s
                .pending_advance()
                .map(|p| (p.unit.0, axial_to_offset(p.hex))),
            outcome: s.outcome(),
            bridges: s
                .map()
                .bridges()
                .map(|(e, state)| {
                    let EdgeView { a, b } = edge(e);
                    BridgeView { a, b, state }
                })
                .collect(),
            pending_bridges: s
                .pending_bridges()
                .iter()
                .map(|p| PendingBridgeView {
                    a: axial_to_offset(p.a),
                    b: axial_to_offset(p.b),
                    side: p.side.0,
                    engineer: p.engineer.0,
                })
                .collect(),
            neutral: s
                .map()
                .closed()
                .filter(|h| !s.is_frozen_hex(*h))
                .map(axial_to_offset)
                .collect(),
            objectives: s
                .objectives()
                .iter()
                .map(|o| ObjectiveView {
                    hex: axial_to_offset(o.hex),
                    vp: o.vp,
                    nm_value: o.nm_value,
                    owner: s.controller(o.hex).map(|c| c.0),
                    income_mod: s.income_mod(o.hex).map(|m| IncomeModView {
                        mult: m.mult,
                        phases_left: m.phases_left,
                    }),
                })
                .collect(),
            air: s
                .air_units()
                .map(|a| AirView {
                    id: a.id.0,
                    class: a.class.clone(),
                    side: a.side.0,
                    base: base_view(&a.base),
                    strength: a.strength,
                    readiness_pct: a.readiness_pct(s.data()),
                    exp: a.exp,
                    fatigue_pct: a.fatigue_pct,
                    sorties: a.sorties,
                    rebased: a.rebased,
                    on_ground: a.on_ground,
                    fighter: s.data().units.get(&a.class).is_ok_and(|c| {
                        c.has_tag(ceasefire_core::data::UnitTag::Intercept)
                            || c.has_tag(ceasefire_core::data::UnitTag::Escort)
                    }),
                    nation: a.nation.clone(),
                    model: a.model.clone(),
                    name: a.name.clone(),
                    radius_hexes: s
                        .data()
                        .units
                        .get(&a.class)
                        .ok()
                        .and_then(|c| c.radius_km)
                        .map_or(0, |km| {
                            ceasefire_core::scale::range_in_hexes(km, s.hex_km())
                        }),
                })
                .collect(),
            airfields: s.map().airfields().map(axial_to_offset).collect(),
            offmap_bases: s
                .offmap_bases()
                .iter()
                .map(|b| OffMapBaseView {
                    id: b.id.clone(),
                    side: b.side.0,
                    edge: b.edge,
                    distance_km: b.distance_km,
                })
                .collect(),
            ceasefires: s
                .ceasefires()
                .map(|c| CeasefireView {
                    nation: c.nation.clone(),
                    side: c.side.0,
                    turn: c.turn,
                    hexes: c.hexes.iter().map(|h| axial_to_offset(*h)).collect(),
                })
                .collect(),
            closed_borders: s.closed_borders(),
            decisions: s
                .decisions()
                .into_iter()
                .map(|d| DecisionView {
                    id: d.decision.id,
                    side: d.decision.side.0,
                    title: d.decision.title,
                    text: d.decision.text,
                    from_turn: d.decision.from_turn,
                    until_turn: d.decision.until_turn,
                    cost: d.decision.cost,
                    taken: d.taken,
                    blocked: d.blocked,
                })
                .collect(),
        };
        if s.variants().fog {
            self.fog_state(&view)
        } else {
            to_json(&view)
        }
    }

    /// R-AIR-02: units, airfields and bridges the aircraft can strike now
    /// (checked by the core's dry run).
    #[wasm_bindgen(js_name = airTargets)]
    pub fn air_targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let id = UnitId(unit);
        let mut out = Vec::new();
        if s.air_unit(id).is_none() {
            return to_json(&out);
        }
        for e in s.units() {
            if s.forecast_air_strike(id, e.id).is_ok() {
                out.push(AirTarget::Unit { target: e.id.0 });
            }
        }
        let mut fields: Vec<Hex> = s
            .air_units()
            .filter_map(|a| match a.base {
                ceasefire_core::game::AirBase::Hex { hex } => Some(hex),
                _ => None,
            })
            .collect();
        fields.sort();
        fields.dedup();
        for h in fields {
            if s.forecast_airfield_strike(id, h).is_ok() {
                out.push(AirTarget::Airfield {
                    hex: axial_to_offset(h),
                });
            }
        }
        if s.variants().source_strike {
            for hex in s.source_hexes() {
                if s.forecast_source_strike(id, hex).is_ok() {
                    out.push(AirTarget::Source {
                        hex: axial_to_offset(hex),
                    });
                }
            }
        }
        for (e, _) in s.map().bridges() {
            let (a, b) = e.hexes();
            if self
                .refusal(Command::AirStrikeBridge { unit: id, a, b })
                .is_none()
            {
                out.push(AirTarget::Bridge {
                    a: axial_to_offset(a),
                    b: axial_to_offset(b),
                });
            }
        }
        to_json(&out)
    }

    /// R-AIR-02 forecast: `target` is `{"kind":"unit","target":id}` or `{"kind":"airfield","hex":[c,r]}`.
    #[wasm_bindgen(js_name = forecastAir)]
    pub fn forecast_air(&self, unit: u32, target: &str) -> Result<String, JsError> {
        let v: serde_json::Value =
            serde_json::from_str(target).map_err(|e| JsError::new(&e.to_string()))?;
        let id = UnitId(unit);
        let evaluate = |s: &GameState| match v.get("kind").and_then(|k| k.as_str()) {
            Some("unit") => {
                let t = v
                    .get("target")
                    .and_then(|t| t.as_u64())
                    .ok_or_else(|| JsError::new("target"))?;
                s.forecast_air_strike(id, UnitId(t as u32)).map_err(js)
            }
            Some(kind @ ("airfield" | "source")) => {
                let hex: [i32; 2] =
                    serde_json::from_value(v.get("hex").cloned().unwrap_or_default())
                        .map_err(|e| JsError::new(&e.to_string()))?;
                let hex = offset_to_axial(hex);
                if kind == "source" {
                    s.forecast_source_strike(id, hex)
                } else {
                    s.forecast_airfield_strike(id, hex)
                }
                .map_err(js)
            }
            _ => Err(JsError::new("kind: unit | airfield | source")),
        };
        self.forecast_projection(true, evaluate)
    }

    /// R-AIR-04: hexes the unit can fly to by helicopter now (the core's
    /// dry run), with the expected SAM losses at each (R-AIR-03).
    #[wasm_bindgen(js_name = heliTargets)]
    pub fn heli_targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimates(self.state.data().rules.unit.max_strength.div_ceil(2), true);
        let s = estimate.as_ref();
        let id = UnitId(unit);
        let mut out = Vec::new();
        if s.unit(id).is_some() {
            for h in s.map().hexes() {
                if let Ok(f) = s.forecast_heli_transfer(id, h) {
                    out.push(HeliTarget {
                        hex: axial_to_offset(h),
                        sam_losses: f.umbrella.losses.expected,
                    });
                }
            }
        }
        to_json(&out)
    }

    /// R-AIR-01: where the aircraft may rebase (own bases, off-map ones included).
    #[wasm_bindgen(js_name = rebaseTargets)]
    pub fn rebase_targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let id = UnitId(unit);
        let Some(a) = s.air_unit(id) else {
            return to_json(&Vec::<BaseView>::new());
        };
        let mut out = Vec::new();
        for h in s.map().hexes() {
            let base = ceasefire_core::game::AirBase::Hex { hex: h };
            if s.is_air_base(a.side, h)
                && self
                    .refusal(Command::Rebase {
                        unit: id,
                        base: base.clone(),
                    })
                    .is_none()
            {
                out.push(base_view(&base));
            }
        }
        for b in s.offmap_bases().iter().filter(|b| b.side == a.side) {
            let base = ceasefire_core::game::AirBase::OffMap { id: b.id.clone() };
            if self
                .refusal(Command::Rebase {
                    unit: id,
                    base: base.clone(),
                })
                .is_none()
            {
                out.push(base_view(&base));
            }
        }
        to_json(&out)
    }

    /// Hexes the unit can end a move in (R-MOVE-01..03).
    pub fn reachable(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let id = UnitId(unit);
        let reach = if estimate.naval_unit(id).is_some() {
            estimate.naval_reachable(id)
        } else {
            estimate.reachable(id)
        };
        let reach: Vec<Reach> = reach
            .map_err(js)?
            .into_iter()
            .map(|(h, cost_halves)| {
                let [col, row] = axial_to_offset(h);
                Reach {
                    col,
                    row,
                    cost_halves,
                }
            })
            .collect();
        to_json(&reach)
    }

    /// Enemy units the unit may attack (adjacent) or bombard (in range) now.
    pub fn targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let id = UnitId(unit);
        if s.naval_unit(id).is_some() {
            return self.naval_targets(id);
        }
        let side = s.unit(id).map(|u| u.side);
        let mut out = Vec::new();
        for enemy in s.units().filter(|e| Some(e.side) != side) {
            if s.forecast_attack(id, enemy.id).is_ok() {
                out.push(Target {
                    target: enemy.id.0,
                    kind: "attack",
                });
            } else if s.forecast_bombard(id, enemy.id).is_ok() {
                out.push(Target {
                    target: enemy.id.0,
                    kind: "bombard",
                });
            }
        }
        to_json(&out)
    }

    fn naval_targets(&self, id: UnitId) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let targets = if s.naval_transported(id) {
            s.landing_targets(id)
                .map_err(js)?
                .into_iter()
                .filter_map(|hex| s.unit_at(hex))
                .map(|enemy| Target {
                    target: enemy.id.0,
                    kind: "attack",
                })
                .collect::<Vec<_>>()
        } else {
            s.units()
                .chain(s.naval_units())
                .filter(|enemy| s.naval_fire_params(id, enemy.id).is_ok())
                .map(|enemy| Target {
                    target: enemy.id.0,
                    kind: "bombard",
                })
                .collect()
        };
        to_json(&targets)
    }

    #[wasm_bindgen(js_name = navalLandingHexes)]
    pub fn naval_landing_hexes(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let hexes = estimate.landing_targets(UnitId(unit)).map_err(js)?;
        to_json(&hexes.into_iter().map(axial_to_offset).collect::<Vec<_>>())
    }

    #[wasm_bindgen(js_name = navalEmbarkHexes)]
    pub fn naval_embark_hexes(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let hexes = estimate.embark_targets(UnitId(unit)).map_err(js)?;
        to_json(&hexes.into_iter().map(axial_to_offset).collect::<Vec<_>>())
    }

    /// R-COMBAT-03: forecast with the same code as the resolution.
    pub fn forecast(&self, unit: u32, target: u32) -> Result<String, JsError> {
        let (u, t) = (UnitId(unit), UnitId(target));
        let evaluate = |s: &GameState| -> Result<serde_json::Value, RuleError> {
            if s.naval_transported(u) {
                let at = s.unit(t).ok_or(RuleError::UnknownUnit(target))?.hex;
                let f = s.forecast_naval_landing(u, at)?;
                return Ok(serde_json::json!({ "kind": "attack", "forecast": f }));
            }
            if s.naval_unit(u).is_some() {
                let f = s.forecast_naval_bombard(u, t)?;
                return Ok(serde_json::json!({ "kind": "bombard", "defender_losses": f }));
            }
            match s.forecast_attack(u, t) {
                Ok(f) => Ok(serde_json::json!({ "kind": "attack", "forecast": f })),
                Err(_) => {
                    let f = s.forecast_bombard(u, t)?;
                    Ok(serde_json::json!({ "kind": "bombard", "defender_losses": f }))
                }
            }
        };
        self.forecast_projection(false, |s| evaluate(s).map_err(js))
    }

    /// R-UI-02 supply layer: `[col, row, value]` for hexes with supply > 0.
    #[wasm_bindgen(js_name = supplyMap)]
    pub fn supply_map(&self, side: u8) -> Result<String, JsError> {
        if self.state.variants().fog && SideId(side) != self.viewer() {
            return Ok("[]".into());
        }
        let m = self
            .estimated()
            .hex_supply(ceasefire_core::side::SideId(side))
            .map_err(js)?;
        let cells: Vec<[i32; 3]> = m
            .iter()
            .map(|(h, v)| {
                let [c, r] = axial_to_offset(h);
                [c, r, i32::from(v)]
            })
            .collect();
        to_json(&cells)
    }

    /// R-SUP-04: the supply `side` would have at `[col, row]` once its unit
    /// enters it — the hex becomes its own (R-MOVE-06) and the unit exerts ZOC.
    #[wasm_bindgen(js_name = supplyIf)]
    pub fn supply_if(&self, side: u8, col: i32, row: i32) -> Result<u8, JsError> {
        let side = ceasefire_core::side::SideId(side);
        if self.state.variants().fog && side != self.viewer() {
            return Ok(0);
        }
        let h = ceasefire_core::scenario::offset_to_axial([col, row]);
        let m = self
            .estimated()
            .hex_supply_if(side, &[(h, side)])
            .map_err(js)?;
        Ok(m.get(h))
    }

    /// R-UI-02 ZOC layer: hexes in the ZOC of `side`'s enemies.
    pub fn zoc(&self, side: u8) -> Result<String, JsError> {
        if self.state.variants().fog && SideId(side) != self.viewer() {
            return Ok("[]".into());
        }
        let hexes: Vec<[i32; 2]> = self
            .estimated()
            .zoc_against(ceasefire_core::side::SideId(side))
            .into_iter()
            .map(axial_to_offset)
            .collect();
        to_json(&hexes)
    }

    /// R-UI-04: the formula inputs of an attack (`[to defender, to attacker]`)
    /// or a bombardment, from the same code as the resolution.
    pub fn explain(&self, unit: u32, target: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let (u, t) = (UnitId(unit), UnitId(target));
        let rules = &estimate.data().rules.combat;
        let params =
            |i: &ceasefire_core::combat::FireInput| ceasefire_core::combat::fire_params(rules, i);
        if estimate.naval_transported(u) {
            let at = estimate
                .unit(t)
                .ok_or_else(|| js(RuleError::UnknownUnit(target)))?
                .hex;
            let inputs = estimate
                .explain_naval_landing(u, at)
                .map_err(js)?
                .ok_or_else(|| js(RuleError::UnknownUnit(target)))?;
            return to_json(&serde_json::json!({
                "kind": "attack", "inputs": inputs,
                "params": inputs.iter().map(params).collect::<Vec<_>>(),
            }));
        }
        if estimate.naval_unit(u).is_some() {
            let input = estimate.explain_naval_bombard(u, t).map_err(js)?;
            return to_json(&serde_json::json!({
                "kind": "bombard", "inputs": [input], "params": [params(&input)],
            }));
        }
        match estimate.explain_attack(u, t) {
            Ok(inputs) => to_json(&serde_json::json!({
                "kind": "attack",
                "inputs": inputs,
                "params": inputs.iter().map(params).collect::<Vec<_>>(),
                // R-COMBAT-07, R-COMBAT-05, R-COMBAT-02 variants (SC alignment).
                "modifiers": estimate.attack_modifiers(u, t).map_err(js)?,
            })),
            Err(_) => {
                let input = estimate.explain_bombard(u, t).map_err(js)?;
                to_json(
                    &serde_json::json!({ "kind": "bombard", "inputs": [input], "params": [params(&input)] }),
                )
            }
        }
    }

    /// R-UI-04 (SC UI item 2): the path a move to [col, row] takes — `[col,row]`
    /// hexes after the start; `[]` if not reachable.
    #[wasm_bindgen(js_name = pathTo)]
    pub fn path_to(&self, unit: u32, col: i32, row: i32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let to = offset_to_axial([col, row]);
        let id = UnitId(unit);
        let path = if estimate.naval_unit(id).is_some() {
            estimate.naval_path_to(id, to)
        } else {
            estimate.path_to(id, to)
        }
        .map_err(js)?
        .unwrap_or_default();
        to_json(&path.into_iter().map(axial_to_offset).collect::<Vec<_>>())
    }

    /// Moves along the core's cheapest path to [col, row].
    #[wasm_bindgen(js_name = moveTo)]
    pub fn move_to(&mut self, unit: u32, col: i32, row: i32) -> Result<String, JsError> {
        let to = offset_to_axial([col, row]);
        let id = UnitId(unit);
        let estimate = self.estimated();
        let naval = estimate.naval_unit(id).is_some();
        let path = if naval {
            estimate.naval_path_to(id, to)
        } else {
            estimate.path_to(id, to)
        }
        .map_err(js)?
        .ok_or_else(|| JsError::new("hex not reachable"))?;
        drop(estimate);
        self.run(if naval {
            Command::NavalMove { unit: id, path }
        } else {
            Command::Move { unit: id, path }
        })
    }

    pub fn attack(&mut self, unit: u32, target: u32) -> Result<String, JsError> {
        let id = UnitId(unit);
        let target = UnitId(target);
        if self.state.naval_transported(id) {
            let to = self
                .state
                .unit(target)
                .ok_or_else(|| js(RuleError::UnknownUnit(target.0)))?
                .hex;
            return self.run(Command::NavalLand { unit: id, to });
        }
        self.run(Command::Attack { unit: id, target })
    }

    pub fn bombard(&mut self, unit: u32, target: u32) -> Result<String, JsError> {
        let id = UnitId(unit);
        let target = UnitId(target);
        self.run(if self.state.naval_unit(id).is_some() {
            Command::NavalBombard { unit: id, target }
        } else {
            Command::Bombard { unit: id, target }
        })
    }

    pub fn advance(&mut self, unit: u32) -> Result<String, JsError> {
        self.run(Command::Advance { unit: UnitId(unit) })
    }

    #[wasm_bindgen(js_name = endPhase)]
    pub fn end_phase(&mut self) -> Result<String, JsError> {
        self.run(Command::EndPhase)
    }

    /// Any command as JSON (`Command`, hexes axial `{q, r}`); returns the events.
    pub fn apply(&mut self, command: &str) -> Result<String, JsError> {
        if !self.state.variants().fog {
            let command =
                serde_json::from_str(command).map_err(|e| JsError::new(&e.to_string()))?;
            return self.run(command);
        }
        let value: serde_json::Value =
            serde_json::from_str(command).map_err(|e| JsError::new(&e.to_string()))?;
        if value["type"] == "fog_ai" {
            let pending = self
                .pending_ai
                .take()
                .ok_or_else(|| JsError::new("no pending AI command"))?;
            return self.run_command(pending, true);
        }
        if value.is_string() && !self.replay_only {
            return Err(JsError::new("replay archive requires a replay copy"));
        }
        let c = fog::unpack(&value)?;
        if !self.replay_only && self.refusal(c.clone()).is_some() {
            return Err(JsError::new("fog action unavailable"));
        }
        self.run(c)
    }

    /// Dry run on a copy: `undefined` if the command would be accepted,
    /// otherwise the rule error. The UI enables actions with this, so it
    /// never disagrees with the rules.
    pub fn check(&self, command: &str) -> Result<Option<String>, JsError> {
        let c: Command = serde_json::from_str(command).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(self.refusal(c))
    }

    fn refusal(&self, c: Command) -> Option<String> {
        if let Some(lock) = self.lesson_lock(&c) {
            return Some(lock);
        }
        self.estimated()
            .into_owned()
            .apply(c)
            .err()
            .map(|e| e.to_string())
    }

    /// R-ACAD-02: a lesson step in the guided mode locks this action (no
    /// lesson — never: normal games do not depend on the tutorial).
    fn lesson_lock(&self, c: &Command) -> Option<String> {
        self.tutorial
            .as_ref()
            .and_then(|t| t.refuses(&self.state, c))
            .map(|l| format!("tutorial lock: {l}"))
    }

    /// R-ECO-02: MPP for `steps` steps of reinforcement.
    #[wasm_bindgen(js_name = reinforceCost)]
    pub fn reinforce_cost(&self, unit: u32, steps: u8, elite: bool) -> Result<u32, JsError> {
        let estimate = self.estimated();
        estimate
            .reinforce_cost(UnitId(unit), steps, elite)
            .map_err(js)
    }

    /// R-MOVE-05: hexes the unit can be transferred to now, with the cost.
    #[wasm_bindgen(js_name = transferTargets)]
    pub fn transfer_targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = &estimate;
        let id = UnitId(unit);
        let Ok(cost) = s.transfer_cost(id) else {
            return to_json(&serde_json::json!({ "cost": null, "hexes": [] }));
        };
        let hexes: Vec<[i32; 2]> = s
            .map()
            .hexes()
            .filter(|&h| s.unit_at(h).is_none() && s.transfer_route(id, h).is_ok())
            .map(axial_to_offset)
            .collect();
        to_json(&serde_json::json!({ "cost": cost, "hexes": hexes }))
    }

    /// R-ECO-02, R-ECO-03, R-TECH-02 for the active side: what can be bought.
    pub fn economy(&self) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let side_id = if s.variants().fog {
            self.viewer()
        } else {
            s.active_side()
        };
        let side = s
            .side(side_id)
            .ok_or_else(|| JsError::new("no active side"))?;
        let purchasable = side
            .purchase_limits
            .iter()
            .map(|(class, limit)| {
                let cost = s.data().units.get(class).map(|c| c.cost_mpp).unwrap_or(0);
                Purchasable {
                    class: class.clone(),
                    cost,
                    left: limit.saturating_sub(side.purchased.get(class).copied().unwrap_or(0)),
                    alt: side.purchase_alt.contains(class),
                    refused: self.refusal(Command::Purchase {
                        class: class.clone(),
                        at: None,
                    }),
                }
            })
            .collect();
        let arrivals = s
            .arrivals()
            .iter()
            .filter(|a| a.side == side_id)
            .map(|a| (a.class.clone(), a.turn, a.at.map(axial_to_offset)))
            .collect();
        let arrival_choices = s
            .arrival_choices(side_id)
            .into_iter()
            .map(axial_to_offset)
            .collect();
        let boosts = s
            .tech_boosts()
            .iter()
            .filter(|b| b.side == side_id)
            .map(|b| {
                let pending = s.pending_boosts().iter().find(|p| p.id == b.id);
                let refused = self.refusal(Command::BuyTechBoost { id: b.id.clone() });
                BoostView {
                    id: b.id.clone(),
                    branch: b.branch,
                    cost: b.cost,
                    turns: b.turns,
                    ready_turn: pending.map(|p| p.ready_turn),
                    bought: s.boost_bought(&b.id),
                    refused,
                }
            })
            .collect();
        to_json(&EconomyView {
            side: side_id.0,
            mpp: side.mpp,
            base_income: side.base_income,
            purchasable,
            arrivals,
            arrival_choices,
            boosts,
        })
    }

    /// R-MOVE-02: bridges the unit can fire at, and canal sides it can bridge.
    #[wasm_bindgen(js_name = bridgeTargets)]
    pub fn bridge_targets(&self, unit: u32) -> Result<String, JsError> {
        let estimate = self.estimated();
        let s = estimate.as_ref();
        let id = UnitId(unit);
        let Some(u) = s.unit(id) else {
            return to_json(&Vec::<BridgeTarget>::new());
        };
        let mut out = Vec::new();
        for (e, _) in s.map().bridges() {
            let (a, b) = e.hexes();
            if self
                .refusal(Command::BombardBridge { unit: id, a, b })
                .is_none()
            {
                out.push(BridgeTarget {
                    kind: "bombard",
                    a: axial_to_offset(a),
                    b: axial_to_offset(b),
                });
            }
        }
        for toward in u.hex.neighbors() {
            if self
                .refusal(Command::BuildBridge { unit: id, toward })
                .is_none()
            {
                out.push(BridgeTarget {
                    kind: "build",
                    a: axial_to_offset(u.hex),
                    b: axial_to_offset(toward),
                });
            }
        }
        to_json(&out)
    }

    fn run(&mut self, command: Command) -> Result<String, JsError> {
        self.run_command(command, false)
    }

    fn run_command(&mut self, command: Command, observed_ai: bool) -> Result<String, JsError> {
        if let Some(lock) = self.lesson_lock(&command) {
            return Err(JsError::new(&lock));
        }
        let visibility = self.state.variants().fog.then(|| {
            let view = self.state.observation(self.viewer());
            let own = view
                .own_units
                .iter()
                .map(|u| u.id.0)
                .chain(view.own_air.iter().map(|u| u.id.0))
                .collect::<BTreeSet<_>>();
            let visible = view
                .visibility
                .units
                .iter()
                .map(|u| u.0)
                .collect::<BTreeSet<_>>();
            (view.side, own, visible)
        });
        let before = undoable(&command).then(|| (self.state.clone(), self.log.len()));
        let events = match self.state.apply(command.clone()) {
            Ok(events) => events,
            Err(error) => {
                if observed_ai {
                    if let Some(ai) = &mut self.ai {
                        ai.on_refused(&self.state, &command);
                    }
                }
                if let Some(t) = &mut self.tutorial {
                    t.observe_refusal(&self.state, &error);
                }
                return Err(if self.state.variants().fog {
                    JsError::new("fog action unavailable")
                } else {
                    js(error)
                });
            }
        };
        if let Some(t) = &mut self.tutorial {
            t.observe(&self.state, &events);
        }
        self.log.push(command);
        // R-MODE-01: a move stopped by a hidden enemy revealed it — no undo.
        let revealed = events
            .iter()
            .any(|e| matches!(e, ceasefire_core::game::Event::MoveStopped { .. }));
        match before {
            Some(b) if !revealed => self.undo.push(b),
            _ => self.undo.clear(),
        }
        if let Some((side, mut own, mut visible)) = visibility {
            let view = self.state.observation(side);
            own.extend(
                view.own_units
                    .iter()
                    .map(|u| u.id.0)
                    .chain(view.own_air.iter().map(|u| u.id.0)),
            );
            visible.extend(view.visibility.units.iter().map(|u| u.0));
            fog::presenter(&events, &own, &visible, side)
        } else {
            to_json(&events)
        }
    }
}

impl Game {
    fn forecast_projection<T: Serialize>(
        &self,
        remembered_sams: bool,
        evaluate: impl Fn(&GameState) -> Result<T, JsError>,
    ) -> Result<String, JsError> {
        if !self.state.variants().fog {
            return to_json(&evaluate(&self.state)?);
        }
        let max = self.state.data().rules.unit.max_strength;
        let hypothesis = |strength| {
            serde_json::to_value(evaluate(&self.estimates(strength, remembered_sams))?)
                .map_err(|e| JsError::new(&e.to_string()))
        };
        let mut center = hypothesis(max.div_ceil(2))?;
        for n in [1, max] {
            fog::widen_values(&mut center, &hypothesis(n)?);
        }
        if remembered_sams {
            center["known_sams"] = serde_json::json!(true);
        }
        to_json(&center)
    }
}
