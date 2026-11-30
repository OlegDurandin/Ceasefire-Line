//! A small inline test range for the tutorial engine's tests (designer
//! decision 2026-11-30: the «Срединные земли» lessons `tut_1…8` are gone,
//! their engine tests run here). 12 × 10 hexes of 10 km, plain with a
//! highway along row 5 from Melva (1,5) to Kordo (10,5) — both cities and
//! supply sources 10 —, a fortified hex at (7,5) and a forest at (4,2).
//! Merid (side 0, the player) holds columns 0–5, Salvera (side 1) 6–11.
//! Only the rules' data files come from `data/` (at run time); the map and
//! the scenario are built here.

use ceasefire_core::game::GameState;
use ceasefire_core::scenario::load_scenario;
use serde_json::{json, Value};

pub const MAP: &str = r#"{
  "width": 12,
  "height": 10,
  "legend": {
    "p": { "terrain": "plain" },
    "c": { "terrain": "city" },
    "f": { "terrain": "fortified" },
    "t": { "terrain": "forest" }
  },
  "terrain": [
    "pppppppppppp",
    "pppppppppppp",
    "pppptppppppp",
    "pppppppppppp",
    "pppppppppppp",
    "pcpppppfppcp",
    "pppppppppppp",
    "pppppppppppp",
    "pppppppppppp",
    "pppppppppppp"
  ],
  "control_legend": { "0": 0, "1": 1 },
  "control": [
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111",
    "000000111111"
  ],
  "roads": [ [ [0, 5], [1, 5], [2, 5], [3, 5], [4, 5], [5, 5], [6, 5], [7, 5], [8, 5], [9, 5], [10, 5], [11, 5] ] ]
}"#;

/// The range's scenario with `units`; top-level keys of `patch` replace the
/// defaults (e.g. `last_turn`, `seed`, `sides`).
pub fn scenario(units: Value, patch: Value) -> String {
    let mut s = json!({
        "id": "test_range",
        "hex_km": 10,
        "supply_decay_ap": 2,
        "seed": 7,
        "start_turn": 1,
        "last_turn": 4,
        "sides": [
            { "id": 0, "key": "mer", "tech": { "armor": 2, "aviation": 2 },
              "national_morale_pct": 85, "mpp": 300, "base_income": 0,
              "purchase_limits": { "infantry": 1 } },
            { "id": 1, "key": "sal", "tech": { "armor": 2 },
              "national_morale_pct": 85, "mpp": 0, "base_income": 0 }
        ],
        "sources": [ { "hex": [1, 5], "value": 10 }, { "hex": [10, 5], "value": 10 } ],
        "cities": [ { "hex": [1, 5], "value": 2 }, { "hex": [10, 5], "value": 2 } ],
        "objectives": [ { "hex": [9, 5], "nm_value": 3, "vp": 5 } ],
        "victory": [
            { "side": 0, "decisive": 20, "victory": 5 },
            { "side": 1, "decisive": 20, "victory": 5 }
        ],
        "units": units
    });
    if let (Some(o), Value::Object(p)) = (s.as_object_mut(), patch) {
        o.extend(p);
    }
    s.to_string()
}

/// A unit of the range: `class`, `side`, offset `hex`, then `extra` fields.
pub fn unit(class: &str, side: u8, hex: [i32; 2], extra: Value) -> Value {
    let mut u = json!({
        "class": class,
        "side": side,
        "hex": hex,
        "morale_pct": if side == 0 { 85 } else { 80 },
        "nation": if side == 0 { "merid" } else { "salvera" }
    });
    if class == "hq" {
        u["hq_rating"] = json!(5);
    }
    if let (Some(o), Value::Object(e)) = (u.as_object_mut(), extra) {
        o.extend(e);
    }
    u
}

/// The two HQs of rating 5 far behind the lines (a scenario without one is
/// an issue for `validate`); append them last so the line units keep ids 1….
pub fn hqs() -> [Value; 2] {
    [
        unit("hq", 0, [0, 9], json!({})),
        unit("hq", 1, [11, 9], json!({})),
    ]
}

/// The range's game with `units` (ids 1… in this order) and the `patch`.
pub fn game(units: Vec<Value>, patch: Value) -> GameState {
    let text = scenario(Value::Array(units), patch);
    let setup = load_scenario(&text, MAP, None).expect("range scenario");
    GameState::new(super::data(), setup).expect("range game").0
}
