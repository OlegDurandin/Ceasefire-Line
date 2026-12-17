//! R-TURN-02, R-SCALE-01 (decision 2026-12-01, `company_scale`): scenarios
//! without the new time and range parameters play byte for byte as before.
//! Each scenario is played AI against AI with a fixed seed; the hash of every
//! command and event (serde JSON, FNV-1a 64) must equal the reference taken
//! before turn length, time of day and range overrides were added.

mod common;

use std::sync::Arc;

use ceasefire_ai::{greedy_next, play_phase, AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::GameState;
use ceasefire_core::scenario::load_scenario;

use common::data_str;

fn data() -> Arc<GameData> {
    Arc::new(
        GameData::from_json(GameDataJson {
            rules: data_str("rules.json"),
            terrain: data_str("terrain.json"),
            units: data_str("units.json"),
            tech: data_str("tech.json"),
        })
        .expect("data/*.json must load"),
    )
}

fn fnv(hash: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *hash ^= u64::from(*b);
        *hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
}

fn start(id: &str) -> (GameState, String) {
    let scenario = data_str(&format!("scenarios/{id}/scenario.json"));
    let events = format!("scenarios/{id}/events.json");
    let events = common::repo_root()
        .join("data")
        .join(&events)
        .is_file()
        .then(|| data_str(&events));
    let setup = load_scenario(
        scenario,
        data_str(&format!("scenarios/{id}/map.json")),
        events,
    )
    .expect("scenario parses");
    let (s, ev) = GameState::new(data(), setup).expect("game starts");
    (s, serde_json::to_string(&ev).unwrap())
}

/// The whole game: the hash of the opening events and of every phase's
/// commands and events, plus the turns played.
fn play(id: &str, params: Option<AiParams>) -> (u64, u32) {
    let (mut s, opening) = start(id);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    fnv(&mut hash, opening.as_bytes());
    let scenario = data_str(&format!("scenarios/{id}/scenario.json"));
    let mut ai = params
        .map(|params| AiV1::new(params, AiHints::from_scenario_json(scenario).unwrap(), 1967));
    for _ in 0..80 {
        if s.outcome().is_some() {
            break;
        }
        let report = if let Some(ai) = ai.as_mut() {
            let max = ai.max_commands();
            play_phase(&mut s, |st| ai.next(st), max)
        } else {
            play_phase(&mut s, greedy_next, 200)
        }
        .expect("phase plays");
        fnv(
            &mut hash,
            serde_json::to_string(&report.commands).unwrap().as_bytes(),
        );
        fnv(
            &mut hash,
            serde_json::to_string(&report.events).unwrap().as_bytes(),
        );
    }
    (hash, s.turn())
}

const SCENARIOS: [&str; 8] = [
    "golan67",
    "sinai67",
    "sixday67",
    "academy_01_cyprus74",
    "academy_02_korea50",
    "academy_03_himalayas62",
    "academy_04_ogaden78",
    "academy_07_vietnam75",
];

/// Reference hashes (greedy for both sides; AI v1 for both sides), taken
/// before `company_scale` on 2026-12-01; the v1 games of «Синай-67» and
/// «Шестидневная война» updated the same day: a bought unit takes the side's
/// nation (R-ECO-02, R-HQ-01) and attaches to its HQs; «Голаны-67» (v1) and
/// «Синай-67» (greedy) updated the same day: victory thresholds re-measured
/// against AI v2 (R-NM-02) change the final outcome event.
/// Affected logs were refreshed on 2026-12-07 for the shared NM encirclement
/// threshold of 4 (R-NM-01). «Синай-67» (greedy and v1) refreshed on
/// 2026-12-13: thresholds 69 / −31 (R-NM-02) change the final outcome event.
/// «Шестидневная война» (v1) refreshed on 2026-12-17: the 44th Brigade leaves
/// for Damascus by its own event from turn 10 (R-EVT-01).
const REFERENCE: [(&str, u64, u64); 8] = [
    ("golan67", 0xc6f0e4e4615e0773, 0xf6da38f7c4014281),
    ("sinai67", 0x387ec048ec15100e, 0xe0ecc797433a5067),
    ("sixday67", 0xf1bee325f7a239fe, 0xc6681d7677ef7608),
    (
        "academy_01_cyprus74",
        0x87c7c618b245d68a,
        0x98fe8cec10043706,
    ),
    ("academy_02_korea50", 0x814619592d270873, 0xa4caed96645cd75f),
    (
        "academy_03_himalayas62",
        0x1f8b6be15fff1190,
        0x89e3172a85d5d979,
    ),
    (
        "academy_04_ogaden78",
        0x1a063aec00d003d0,
        0x12d36fd3fb3287ec,
    ),
    (
        "academy_07_vietnam75",
        0x587d05ffe439cc15,
        0x9b33739134e9f629,
    ),
];

#[test]
fn r_turn_02_old_scenarios_play_byte_for_byte_as_before() {
    let params = AiParams::from_json(data_str("ai.json")).unwrap();
    let mut got = Vec::new();
    for id in SCENARIOS {
        let (greedy, _) = play(id, None);
        let (v1, _) = play(id, Some(params.clone()));
        got.push((id, greedy, v1));
    }
    let print: Vec<String> = got
        .iter()
        .map(|(id, g, v)| format!("    (\"{id}\", {g:#018x}, {v:#018x}),"))
        .collect();
    assert_eq!(
        got,
        REFERENCE.to_vec(),
        "game logs changed:\n{}",
        print.join("\n")
    );
}

/// R-AI-01: strategic v2 references with and without pass exploitation,
/// refreshed where the shared NM encirclement threshold changes a log (R-NM-01).
/// The first column is the v2 of `ai.json`: since 2026-12-13 (designer
/// decision on «Синай-67») with the pass exploitation and the ring relief;
/// the second — v2 without them (`exploitation_units` 0, `ring_relief` off,
/// no storm radius), the v2 of 2026-12-07. «Шестидневная война» (first
/// column) refreshed on 2026-12-17: the 44th Brigade's own event (R-EVT-01).
#[test]
fn r_ai_01_v2_pass_exploitation_command_and_event_baselines() {
    let standard = AiParams::for_player(data_str("ai.json"), "v2").unwrap();
    let mut exploitation = standard.clone();
    exploitation.v2.exploitation_units = 0;
    exploitation.v2.ring_relief = false;
    exploitation.v2.exploitation_storm_radius = None;
    let expected = [
        ("golan67", 0x94e4c9536eee7046, 0x94e4c9536eee7046),
        ("sinai67", 0xcc199583ebfcf8e5, 0xb8890ceca4a8b5d4),
        ("sixday67", 0xaa686c36c9ebe075, 0xa80f520af8afadd5),
        ("golan73", 0x08ca92a87568492c, 0x08ca92a87568492c),
        ("crossing73", 0x91cd64cde2147699, 0x91cd64cde2147699),
        ("canal73", 0x6418f4fe6fca8530, 0x6418f4fe6fca8530),
    ];
    let got = expected.map(|(id, _, _)| {
        (
            id,
            play(id, Some(standard.clone())).0,
            play(id, Some(exploitation.clone())).0,
        )
    });
    let print = got
        .iter()
        .map(|(id, base, with_operation)| {
            format!("    (\"{id}\", {base:#018x}, {with_operation:#018x}),")
        })
        .collect::<Vec<_>>();
    assert_eq!(got, expected, "v2 game logs changed:\n{}", print.join("\n"));
}
