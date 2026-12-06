//! R-MODE-01: faction-scoped browser observations and command presentation.

use std::{borrow::Cow, collections::BTreeSet, fmt::Write};

use ceasefire_core::{
    game::{Command, Event, GameState},
    scenario::axial_to_offset,
    side::SideId,
};
use serde::Serialize;
use serde_json::{json, Value};
use wasm_bindgen::JsError;

use super::{to_json, Game};

const ARCHIVE_PREFIX: char = '~';

/// Local save transport. The browser only presents the projected state and
/// events; this deterministic archive can still be restored without a server.
pub(super) fn pack(command: &Command) -> Result<String, JsError> {
    let bytes = serde_json::to_vec(command).map_err(|e| JsError::new(&e.to_string()))?;
    let mut result = String::with_capacity(bytes.len() * 2 + 1);
    result.push(ARCHIVE_PREFIX);
    for byte in bytes {
        write!(result, "{byte:02x}").map_err(|e| JsError::new(&e.to_string()))?;
    }
    Ok(result)
}

pub(super) fn unpack(value: &Value) -> Result<Command, JsError> {
    let Some(encoded) = value.as_str().and_then(|s| s.strip_prefix(ARCHIVE_PREFIX)) else {
        return serde_json::from_value(value.clone()).map_err(|e| JsError::new(&e.to_string()));
    };
    let digit = |b| match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(JsError::new("invalid replay archive")),
    };
    let (pairs, remainder) = encoded.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(JsError::new("invalid replay archive"));
    }
    let bytes = pairs
        .iter()
        .map(|pair| Ok(digit(pair[0])? * 16 + digit(pair[1])?))
        .collect::<Result<Vec<_>, JsError>>()?;
    serde_json::from_slice(&bytes).map_err(|e| JsError::new(&e.to_string()))
}

impl Game {
    pub(super) fn viewer(&self) -> SideId {
        self.observer.unwrap_or_else(|| self.state.active_side())
    }

    pub(super) fn estimates(&self, strength: u8, remembered_sams: bool) -> Cow<'_, GameState> {
        if self.state.variants().fog {
            Cow::Owned(
                self.state
                    .observed_estimate(self.viewer(), strength, remembered_sams),
            )
        } else {
            Cow::Borrowed(&self.state)
        }
    }

    pub(super) fn estimated(&self) -> Cow<'_, GameState> {
        self.estimates(self.state.data().rules.unit.max_strength.div_ceil(2), false)
    }

    pub(super) fn fog_state(&self, view: &impl Serialize) -> Result<String, JsError> {
        let side = self.viewer();
        let obs = self.state.observation(side);
        let now = self.state.turn();
        let mut value = serde_json::to_value(view).map_err(|e| JsError::new(&e.to_string()))?;
        for key in ["units", "naval", "air"] {
            if let Some(list) = value[key].as_array_mut() {
                list.retain_mut(|unit| {
                    if unit["side"] == side.0 {
                        if let Some(obj) = unit.as_object_mut() {
                            for hq in ["pinned_hq", "attached_hq"] {
                                if obj.get(hq).and_then(Value::as_u64).is_some_and(|id| {
                                    !obs.visibility
                                        .units
                                        .contains(&ceasefire_core::game::UnitId(id as u32))
                                }) {
                                    obj.insert(hq.into(), Value::Null);
                                }
                            }
                        }
                        return true;
                    }
                    let id = ceasefire_core::game::UnitId(
                        unit["id"].as_u64().unwrap_or_default() as u32
                    );
                    let Some(c) = obs.enemies.get(&id) else {
                        return false;
                    };
                    let [col, row] = axial_to_offset(c.hex);
                    *unit = json!({
                        "id": c.id, "side": c.side, "class": c.class, "col": col, "row": row,
                        "naval": c.naval, "nation": c.nation, "fog_contact": true,
                        "strength": c.strength, "exp": c.exp,
                        "intel_turn": c.dated(now, true),
                        "sam_radius_hexes": c.sam_radius_hexes,
                        "base": { "kind": "hex", "hex": [col, row] },
                        "terrain": self.state.map().cell(c.hex).map(|h| &h.terrain),
                    });
                    true
                });
            }
        }
        let visible_hex = |cell: &Value| {
            serde_json::from_value::<[i32; 2]>(cell.clone())
                .ok()
                .is_some_and(|p| {
                    obs.visibility
                        .hexes
                        .contains(&ceasefire_core::scenario::offset_to_axial(p))
                })
        };
        for key in ["sources", "fortifications"] {
            if let Some(list) = value[key].as_array_mut() {
                list.retain(|entry| visible_hex(&entry["hex"]));
            }
        }
        if let Some(ports) = value["ports"].as_array_mut() {
            for port in ports {
                if !visible_hex(&port["hex"]) {
                    port["blockaded"] = json!(false);
                    port["supply"] = Value::Null;
                }
            }
        }
        if let Some(bridges) = value["pending_bridges"].as_array_mut() {
            bridges.retain(|bridge| bridge["side"] == side.0);
        }
        if self.state.active_side() != side {
            value["pending_advance"] = Value::Null;
        }
        if let Some(sides) = value["sides"].as_array_mut() {
            for other in sides.iter_mut().filter(|other| other["id"] != side.0) {
                if let Some(o) = other.as_object_mut() {
                    for key in ["mpp", "income_bonus_pct", "exp_bonus", "spotting_bonus"] {
                        o.remove(key);
                    }
                }
            }
        }
        if let Some(bases) = value["offmap_bases"].as_array_mut() {
            bases.retain(|base| base["side"] == side.0);
        }
        if let Some(decisions) = value["decisions"].as_array_mut() {
            decisions.retain(|decision| decision["side"] == side.0);
        }
        value["fog"] = json!({
            "viewer": side,
            "visible_hexes": obs.visibility.hexes.into_iter().map(axial_to_offset).collect::<Vec<_>>(),
            "last_known": obs.last_known.values().map(|c| json!({
                "id": c.id, "side": c.side, "class": c.class, "hex": axial_to_offset(c.hex),
                "strength": c.strength, "exp": c.exp, "air": c.air,
                "intel_turn": c.dated(now, false),
                "sam_radius_hexes": c.sam_radius_hexes,
            })).collect::<Vec<_>>(),
        });
        to_json(&value)
    }
}

/// R-MODE-01: only public or participant events reach the HUD. Enemy movements
/// are seen as changes of contact on the map, never as a complete path.
pub(super) fn presenter(
    events: &[Event],
    own: &BTreeSet<u32>,
    visible: &BTreeSet<u32>,
    side: SideId,
) -> Result<String, JsError> {
    let mut public = Vec::new();
    for event in events {
        let mut value = serde_json::to_value(event).map_err(|e| JsError::new(&e.to_string()))?;
        let kind = value["type"].as_str().unwrap_or_default();
        let owned = |key: &str| {
            value[key]
                .as_u64()
                .is_some_and(|id| own.contains(&(id as u32)))
        };
        let observed = |key: &str| {
            value[key]
                .as_u64()
                .is_some_and(|id| visible.contains(&(id as u32)))
        };
        let keep = match kind {
            "phase_started" | "game_over" | "objective_changed" => true,
            "combat_resolved" => [("attacker", "defender"), ("defender", "attacker")]
                .iter()
                .any(|(a, b)| owned(a) && observed(b)),
            "bombarded" | "naval_bombarded" | "air_strike" => {
                (owned("unit") && observed("target")) || (owned("target") && observed("unit"))
            }
            "sam_fire" if owned("target") && !observed("sam") => {
                value = json!({"type": "fog_sam_fire", "target": value["target"], "losses": value["losses"]});
                true
            }
            "sam_fire" => owned("target") || (owned("sam") && observed("target")),
            "air_battle" => (owned("a") && observed("b")) || (owned("b") && observed("a")),
            "unit_moved" | "naval_moved" | "transferred" | "retreated" | "advanced"
            | "unit_destroyed" | "aircraft_destroyed" | "naval_destroyed" | "reinforced"
            | "heli_transferred" | "rebased" | "move_stopped" | "air_ground_set" => owned("unit"),
            "purchased" | "tech_boost_bought" | "tech_boost_completed" => value["side"] == side.0,
            _ => false,
        };
        if keep {
            if let Some(obj) = value.as_object_mut() {
                for key in ["params", "exchange", "return_params"] {
                    obj.remove(key);
                }
            }
            public.push(value);
        }
    }
    if public.is_empty() {
        public.push(json!({"type": "fog_action"}));
    }
    to_json(&public)
}

/// Merge only loss bands from alternative known-information hypotheses.
pub(super) fn widen_values(center: &mut Value, edge: &Value) {
    if let Some(values) = center.as_object_mut() {
        if let (Some(a), Some(b), Some(c), Some(d)) = (
            values.get("low").and_then(Value::as_u64),
            values.get("high").and_then(Value::as_u64),
            edge["low"].as_u64(),
            edge["high"].as_u64(),
        ) {
            values.insert("low".into(), json!(a.min(c)));
            values.insert("high".into(), json!(b.max(d)));
        } else {
            for (key, value) in values {
                widen_values(value, &edge[key]);
            }
        }
    }
}
