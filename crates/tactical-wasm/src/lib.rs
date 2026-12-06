//! Browser bridge of the mobile tactical client (T-TECH-01, T-UI-01/02):
//! its own WASM bundle (the tactical rules, the tactical AI and the parts of
//! the core they use), separate from the desktop's `crates/wasm`. JSON in,
//! JSON out; all rules stay in `ceasefire-tactical`.
//!
//! The player commands the attacker (T-MODE-01/02: tactics are played by the
//! attacker); the view hides defender units the attacker does not see
//! (T-LOS-02), marks the hexes out of the player's sight and keeps "ghosts"
//! of enemy units seen earlier where they were last seen (T-LOS-02).

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_ai::tactical::{reachable, TacticalAi};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::hex::Hex;
use ceasefire_core::scenario::axial_to_offset;
use ceasefire_core::tactical::Role;
use ceasefire_tactical::battle::{other, Battle, TurnMode};
use ceasefire_tactical::{
    build_historical, Action, HistoricalBattle, TacCommand, TacMapFile, TacRules,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn js(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn off(h: Hex) -> [i32; 2] {
    axial_to_offset(h)
}

#[derive(Serialize)]
struct CellView {
    col: i32,
    row: i32,
    terrain: String,
    level: u8,
    /// A known minefield.
    mine: bool,
    key_point: bool,
    control: Option<Role>,
    smoke: bool,
    /// In sight of the player's units now (T-LOS-01); out of sight — fog.
    seen: bool,
}

#[derive(Serialize)]
struct UnitView {
    id: u32,
    role: Role,
    kind: String,
    name: Option<String>,
    col: i32,
    row: i32,
    steps: u8,
    /// Steps at the start of the battle (the strength bar).
    max_steps: u8,
    damage: u8,
    readiness_pct: u8,
    exp_stars: u8,
    entrench: u8,
    armor: bool,
    attack_soft: f64,
    attack_hard: f64,
    defense: f64,
    move_points: u32,
    range: u32,
    on_map: bool,
    arrives: Option<u32>,
    suppressed: bool,
    overwatch: bool,
    activated: bool,
}

#[derive(Serialize)]
struct Calls {
    artillery: u8,
    mortar: u8,
    air: u8,
    any: u8,
}

#[derive(Serialize)]
struct View<'a> {
    turn: u32,
    max_turns: u32,
    night: bool,
    /// T-TURN-01: the turn order (IGOUGO with overwatch by default).
    mode: TurnMode,
    /// The side whose phase (IGOUGO) or activation it is.
    active: Role,
    passed: [bool; 2],
    cols: i32,
    rows: i32,
    cells: Vec<CellView>,
    units: Vec<UnitView>,
    calls: [Calls; 2],
    /// Enemy units seen earlier, out of sight now (T-LOS-02).
    ghosts: Vec<Ghost>,
    score: ceasefire_tactical::TacResult,
    result: &'a Option<ceasefire_tactical::TacResult>,
}

/// Where an enemy unit was last seen (T-LOS-02).
#[derive(Serialize, Clone)]
struct Ghost {
    id: u32,
    kind: String,
    col: i32,
    row: i32,
    /// Steps when last seen.
    steps: u8,
    /// Turn when last seen.
    turn: u32,
    #[serde(skip)]
    hex: Hex,
}

#[derive(Serialize)]
struct MoveView {
    col: i32,
    row: i32,
    path: Vec<[i32; 2]>,
}

#[derive(Serialize)]
struct TargetView {
    id: u32,
    fire: bool,
    assault: bool,
}

#[derive(Serialize)]
struct ForecastView {
    shot: ceasefire_tactical::battle::FireForecast,
    /// The target's return fire (adjacent fire, assault).
    reply: Option<ceasefire_tactical::battle::FireForecast>,
}

/// A historical battle in the browser.
#[wasm_bindgen]
pub struct TacticalGame {
    battle: Battle,
    ai: TacticalAi,
    /// The player's side (the attacker).
    player: Role,
    /// Steps of every unit at the start (the strength bar).
    max_steps: BTreeMap<u32, u8>,
    /// Enemy units the player has seen: where and when last (T-LOS-02).
    last_seen: BTreeMap<u32, Ghost>,
}

#[wasm_bindgen]
impl TacticalGame {
    /// `rules`, `terrain`, `units`, `tech` — `data/*.json`; `tactical` —
    /// `data/tactical.json`; `battle` — `data/tactical/<id>/battle.json`;
    /// `map` — its map file ("" — the synthetic map by seed).
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(constructor)]
    pub fn new(
        rules: &str,
        terrain: &str,
        units: &str,
        tech: &str,
        tactical: &str,
        battle: &str,
        map: &str,
        seed: u64,
    ) -> Result<TacticalGame, JsError> {
        let data = GameData::from_json(GameDataJson {
            rules,
            terrain,
            units,
            tech,
        })
        .map_err(js)?;
        let tac = Arc::new(TacRules::from_json(tactical).map_err(js)?);
        let hb = HistoricalBattle::from_json(battle).map_err(js)?;
        let file = if map.trim().is_empty() {
            None
        } else {
            Some(TacMapFile::from_json(map).map_err(js)?)
        };
        let battle = build_historical(tac, &data, &hb, file.as_ref(), seed, TurnMode::default())
            .map_err(js)?;
        let max_steps = battle.units.values().map(|u| (u.id, u.steps)).collect();
        let mut game = TacticalGame {
            battle,
            ai: TacticalAi::new(seed),
            player: Role::Attacker,
            max_steps,
            last_seen: BTreeMap::new(),
        };
        game.track();
        Ok(game)
    }

    /// T-LOS-02 ghosts: remember where visible enemy units are; forget the
    /// destroyed ones and those whose hex a player's unit now stands next
    /// to (it would see them there).
    fn track(&mut self) {
        let b = &self.battle;
        let enemy = other(self.player);
        for u in b.alive(enemy) {
            if b.visible_to(self.player, u) {
                let [col, row] = off(u.hex);
                self.last_seen.insert(
                    u.id,
                    Ghost {
                        id: u.id,
                        kind: u.kind.clone(),
                        col,
                        row,
                        steps: u.steps,
                        turn: b.turn,
                        hex: u.hex,
                    },
                );
            }
        }
        self.last_seen.retain(|id, g| {
            b.unit(*id).is_some_and(|u| u.steps > 0)
                && !b.alive(self.player).any(|o| o.hex.distance(g.hex) <= 1)
        });
    }

    /// Is it the player's activation (and the battle not over)?
    #[wasm_bindgen(js_name = playerToAct)]
    pub fn player_to_act(&self) -> bool {
        self.battle.result.is_none() && self.battle.active == self.player
    }

    /// The battle as the player sees it (JSON).
    pub fn view(&self) -> Result<String, JsError> {
        let b = &self.battle;
        let smoke: Vec<Hex> = b
            .smoke
            .iter()
            .filter(|(_, t)| **t >= b.turn)
            .map(|(h, _)| *h)
            .collect();
        let cells = b
            .map
            .cells
            .iter()
            .map(|(h, c)| {
                let [col, row] = off(*h);
                CellView {
                    col,
                    row,
                    terrain: c.terrain.clone(),
                    level: c.level,
                    mine: c.mine && c.mine_known,
                    key_point: b.map.key_points.contains(h),
                    control: b.control.get(h).copied(),
                    smoke: smoke.contains(h),
                    seen: b.hex_seen_by(self.player, *h),
                }
            })
            .collect();
        let units = b
            .units
            .values()
            .filter(|u| u.steps > 0)
            .filter(|u| u.role == self.player || (u.on_map(b.turn) && b.visible_to(self.player, u)))
            .map(|u| {
                let [col, row] = off(u.hex);
                let k = b.rules.units.get(&u.kind);
                UnitView {
                    id: u.id,
                    role: u.role,
                    kind: u.kind.clone(),
                    name: u.name.clone(),
                    col,
                    row,
                    steps: u.steps,
                    max_steps: self.max_steps.get(&u.id).copied().unwrap_or(u.steps),
                    damage: u.damage,
                    readiness_pct: u.readiness_pct,
                    exp_stars: u.exp_stars,
                    entrench: u.entrench,
                    armor: u.armor,
                    attack_soft: u.attack_soft,
                    attack_hard: u.attack_hard,
                    defense: u.defense,
                    move_points: k.map_or(0, |k| k.move_points),
                    range: k.map_or(0, |k| k.range),
                    on_map: u.on_map(b.turn),
                    arrives: u.arrives,
                    suppressed: u.suppressed,
                    overwatch: u.overwatch,
                    activated: u.activated,
                }
            })
            .collect();
        let calls = |role: Role| {
            let s = &b.support[if role == Role::Attacker { 0 } else { 1 }];
            Calls {
                artillery: s.artillery,
                mortar: s.mortar,
                air: s.air,
                any: s.any,
            }
        };
        serde_json::to_string(&View {
            turn: b.turn,
            max_turns: b.max_turns,
            night: b.night,
            mode: b.mode,
            active: b.active,
            passed: b.passed,
            cols: b.map.cols,
            rows: b.map.rows,
            cells,
            units,
            calls: [calls(Role::Attacker), calls(Role::Defender)],
            ghosts: self
                .last_seen
                .values()
                .filter(|g| b.unit(g.id).is_some_and(|u| !b.visible_to(self.player, u)))
                .cloned()
                .collect(),
            score: b.score(),
            result: &b.result,
        })
        .map_err(js)
    }

    /// Hexes the unit can move to now, with paths (offset coordinates).
    pub fn moves(&self, unit: u32) -> Result<String, JsError> {
        let b = &self.battle;
        let Some(u) = b.unit(unit) else {
            return Ok("[]".into());
        };
        let list: Vec<MoveView> = reachable(b, u)
            .into_iter()
            .map(|(h, p)| {
                let [col, row] = off(h);
                MoveView {
                    col,
                    row,
                    path: p.into_iter().map(off).collect(),
                }
            })
            .collect();
        serde_json::to_string(&list).map_err(js)
    }

    /// Visible enemies the unit can fire at or assault now.
    pub fn targets(&self, unit: u32) -> Result<String, JsError> {
        let b = &self.battle;
        let Some(u) = b.unit(unit) else {
            return Ok("[]".into());
        };
        // T-UNIT-02: a fixed fire point (move 0) does not assault.
        let movable = b
            .rules
            .units
            .get(&u.kind)
            .is_some_and(|k| k.move_points > 0);
        let list: Vec<TargetView> = b
            .alive(other(u.role))
            .filter(|t| b.visible_to(u.role, t))
            .map(|t| TargetView {
                id: t.id,
                fire: b.fire_params(u, t, false, false).is_some(),
                assault: movable && !u.suppressed && b.fire_params(u, t, false, true).is_some(),
            })
            .filter(|t| t.fire || t.assault)
            .collect();
        serde_json::to_string(&list).map_err(js)
    }

    /// Forecast of a fire or an assault (T-COMBAT-01, R-COMBAT-03): the
    /// shot and the target's reply; "null" if impossible.
    pub fn forecast(&self, shooter: u32, target: u32, assault: bool) -> Result<String, JsError> {
        let b = &self.battle;
        let Some(shot) = b.forecast(shooter, target, false, assault) else {
            return Ok("null".into());
        };
        let adjacent = match (b.unit(shooter), b.unit(target)) {
            (Some(s), Some(t)) => s.hex.is_adjacent(t.hex),
            _ => false,
        };
        let reply = if (assault || adjacent) && !shot.ambush {
            b.forecast(target, shooter, false, assault)
        } else {
            None
        };
        serde_json::to_string(&ForecastView { shot, reply }).map_err(js)
    }

    /// Applies the player's command (JSON `TacCommand`); returns the events.
    pub fn apply(&mut self, command: &str) -> Result<String, JsError> {
        if !self.player_to_act() {
            return Err(js("not the player's activation"));
        }
        let cmd: TacCommand = serde_json::from_str(command).map_err(js)?;
        // A refused order leaves the battle as it was (some refusals come
        // mid-move): the client's save replays only accepted orders (T-UI-03).
        let before = self.battle.clone();
        let ev = match self.battle.apply(cmd) {
            Ok(ev) => ev,
            Err(e) => {
                self.battle = before;
                return Err(js(e));
            }
        };
        self.track();
        serde_json::to_string(&ev).map_err(js)
    }

    /// Surrender (T-RES-04): the result by the current score.
    pub fn resign(&mut self) -> Result<String, JsError> {
        let ev = self.battle.apply(TacCommand::Resign).map_err(js)?;
        serde_json::to_string(&ev).map_err(js)
    }

    /// One command of the AI for the active (enemy) side; returns
    /// `{command, events}`. An illegal AI command (never expected) becomes a
    /// wait, then a pass.
    #[wasm_bindgen(js_name = aiStep)]
    pub fn ai_step(&mut self) -> Result<String, JsError> {
        if self.battle.result.is_some() || self.battle.active == self.player {
            return Err(js("not the AI's activation"));
        }
        let cmd = self.ai.next(&self.battle);
        let (cmd, ev) = match self.battle.apply(cmd.clone()) {
            Ok(ev) => (cmd, ev),
            Err(_) => {
                let unit = self
                    .battle
                    .alive(self.battle.active)
                    .find(|u| !u.activated)
                    .map(|u| u.id);
                let fallback = match unit {
                    Some(unit) => TacCommand::Act {
                        unit,
                        support: None,
                        action: Action::Wait,
                    },
                    None => TacCommand::Pass,
                };
                let ev = self.battle.apply(fallback.clone()).map_err(js)?;
                (fallback, ev)
            }
        };
        self.track();
        serde_json::to_string(&serde_json::json!({ "command": cmd, "events": ev })).map_err(js)
    }

    /// The command log (T-RES-04: the battle is replayed from it).
    pub fn log(&self) -> Result<String, JsError> {
        serde_json::to_string(&self.battle.log).map_err(js)
    }
}
