mod common;

use std::sync::Arc;

use ceasefire_ai::{play_phase, play_phase_with_refusals, AiHints, AiParams, AiV1};
use ceasefire_core::{
    data::{GameData, GameDataJson},
    game::{Command, GameState, NewGameOptions, UnitId},
    hex::Hex,
    scenario::load_scenario,
    side::SideId,
};
use serde_json::{json, Value};

const A: SideId = SideId(0);
const ART: UnitId = UnitId(1);
const STRIKE: UnitId = UnitId(2);
const TARGET: UnitId = UnitId(3);

fn unit(class: &str, side: u8, pos: [u8; 2], strength: u8) -> Value {
    json!({"class": class, "side": side, "hex": pos, "strength": strength, "morale_pct": 90})
}

fn fixture(units: Vec<Value>, bonus: u8, separated: bool) -> GameState {
    let objectives = if separated {
        json!([{"hex":[3,0], "nm_value":0, "vp":10}])
    } else {
        json!([])
    };
    fixture_with_objectives(units, bonus, separated, objectives)
}

fn fixture_with_objectives(
    units: Vec<Value>,
    bonus: u8,
    separated: bool,
    objectives: Value,
) -> GameState {
    let terrain = if separated {
        "pppppwwppp"
    } else {
        "pppppppppp"
    };
    let map = json!({
        "width": 10, "height": 1,
        "legend": {"p": {"terrain":"plain"}, "w":{"terrain":"water"}},
        "terrain": [terrain], "control_legend": {"a":0,"b":1},
        "control":["aaabbbbbbb"], "airfields":[[0,0]],
    });
    let base = |id, key| {
        json!({
            "id":id, "key":key, "tech": {"air_defense":2}, "national_morale_pct":100,
            "mpp":0, "base_income":0, "loss_sensitivity":1
        })
    };
    let scenario = json!({
        "id":"ai-fog", "seed":1, "hex_km":10, "last_turn":6,
        "sides":[base(0,"isr"),base(1,"syr")], "units":units, "objectives":objectives,
        "sources":[{"hex":[0,0],"value":10},{"hex":[9,0],"value":10}]
    });
    let mut setup = load_scenario(&scenario.to_string(), &map.to_string(), None).unwrap();
    NewGameOptions {
        fog: Some(true),
        spotting_bonus: [(0, bonus)].into(),
        ..Default::default()
    }
    .apply(&mut setup)
    .unwrap();
    let data = GameData::from_json(GameDataJson {
        rules: common::data_str("rules.json"),
        terrain: common::data_str("terrain.json"),
        units: common::data_str("units.json"),
        tech: common::data_str("tech.json"),
    })
    .unwrap();
    GameState::new(Arc::new(data), setup).unwrap().0
}

fn ai(player: &str) -> AiV1 {
    let params = AiParams::for_player(common::data_str("ai.json"), player).unwrap();
    AiV1::new(params, AiHints::default(), 1).with_fog_trace(true)
}

#[test]
fn r_mode_01_ai_phases_ignore_hidden_units() {
    let own = unit("artillery", 0, [0, 0], 10);
    for player in ["v1", "v2"] {
        let phase = |units| {
            let mut s = fixture(units, 0, true);
            assert!(s.observation(A).enemies.is_empty());
            let mut planner = ai(player);
            play_phase(&mut s, |s| planner.next(s), 100)
                .unwrap()
                .commands
        };
        let empty = phase(vec![own.clone()]);
        assert!(
            empty.iter().any(|c| matches!(c, Command::Move { .. })),
            "{player}: {empty:?}"
        );
        assert_eq!(empty, phase(vec![own.clone(), unit("tank", 1, [9, 0], 1)]));
        assert_eq!(
            empty,
            phase(vec![
                own.clone(),
                unit("tank", 1, [8, 0], 10),
                unit("artillery", 1, [9, 0], 6)
            ])
        );
    }
}

/// R-MODE-01 (SC adaptation, designer 2026-12-06): an order into a hidden
/// enemy is no longer refused — the move stops where the enemy is detected
/// (here it enters the first hex of the ZOC of the infantry at the path's
/// end and stops there, as an ordinary ZOC stop). The AI goes on with the
/// phase: the stopped unit moves no more but, like any unit stopped in ZOC,
/// attacks the enemy it found with the AP left (R-MOVE-04).
#[test]
fn r_mode_01_ai_continues_after_a_move_stopped_by_a_hidden_enemy() {
    let mut state = fixture_with_objectives(
        vec![
            unit("tank", 0, [0, 0], 10),
            unit("tank", 0, [1, 0], 10),
            unit("infantry", 1, [4, 0], 10),
        ],
        0,
        false,
        json!([{"hex":[4,0],"nm_value":0,"vp":10}]),
    );
    let move_into_fog = Command::Move {
        unit: ART,
        path: vec![
            Hex::new(1, 0),
            Hex::new(2, -1),
            Hex::new(3, -1),
            Hex::new(4, -2),
        ],
    };
    let view = state.observation(A);
    assert!(view.enemies.is_empty());
    state
        .planning_estimate(&view, |_, _| None)
        .apply(move_into_fog.clone())
        .unwrap();
    let mut first = Some(move_into_fog.clone());
    let mut planner = ai("v2");
    let result = play_phase_with_refusals(
        &mut state,
        |state, refused| {
            if let Some(command) = first.take() {
                return command;
            }
            if let Some(command) = refused {
                planner.on_refused(state, command);
            }
            planner.next(state)
        },
        100,
        true,
    )
    .unwrap();
    assert_eq!(result.commands[0], move_into_fog);
    assert!(result.events.iter().any(|e| matches!(
        e,
        ceasefire_core::game::Event::MoveStopped { unit: ART, at, .. } if *at == Hex::new(3, -1)
    )));
    assert_eq!(result.forced_end, None);
    assert!(result.commands.iter().any(|c| matches!(
        c,
        Command::Attack {
            unit: ART,
            target: TARGET
        }
    )));
    assert_eq!(
        result
            .commands
            .iter()
            .filter(|c| matches!(c, Command::Move { unit: ART, .. }))
            .count(),
        1,
        "the stopped unit moves no more"
    );
}

#[test]
fn r_mode_01_ai_v2_can_finish_on_the_observed_frontier() {
    let s = fixture(
        vec![unit("tank", 0, [0, 0], 10), unit("infantry", 1, [3, 0], 10)],
        0,
        true,
    );
    assert!(s.observation(A).enemies.is_empty());
    let mut params = AiParams::for_player(common::data_str("ai.json"), "v2").unwrap();
    assert!(params.fog.frontier_move);
    let current = AiV1::new(params.clone(), AiHints::default(), 1).next(&s);
    params.fog.frontier_move = false;
    let baseline = AiV1::new(params, AiHints::default(), 1).next(&s);
    assert_eq!(
        baseline,
        Command::Move {
            unit: ART,
            path: vec![Hex::new(1, 0)],
        }
    );
    assert_eq!(
        current,
        Command::Move {
            unit: ART,
            path: vec![Hex::new(1, 0), Hex::new(2, -1)],
        }
    );
    let mut s = s;
    s.apply(current).unwrap();
    assert!(s.observation(A).enemies.contains_key(&UnitId(2)));
}

#[test]
fn r_ai_01_v2_fog_keeps_a_garrison_based_on_estimated_steps() {
    let mut params = AiParams::for_player(common::data_str("ai.json"), "v2").unwrap();
    assert!(params.fog.garrison_min_steps > 0);
    let make = |enemy_at| {
        fixture_with_objectives(
            vec![
                unit("tank", 0, [0, 0], 10),
                unit("infantry", 1, [enemy_at, 0], 1),
            ],
            0,
            false,
            json!([{"hex":[0,0],"nm_value":0,"vp":10},{"hex":[5,0],"nm_value":0,"vp":20}]),
        )
    };
    let visible = make(2);
    assert_eq!(visible.observation(A).enemies[&UnitId(2)].strength, None);
    let command = |state: &GameState, params| AiV1::new(params, AiHints::default(), 1).next(state);
    assert_eq!(command(&visible, params.clone()), Command::EndPhase);
    let hidden = make(3);
    assert!(hidden.observation(A).enemies.is_empty());
    assert!(matches!(
        command(&hidden, params.clone()),
        Command::Move { .. }
    ));
    params.fog.garrison_min_steps = 0;
    assert!(matches!(command(&visible, params), Command::Move { .. }));
}

#[test]
fn r_mode_01_ai_uses_class_prior_instead_of_hidden_strength() {
    for player in ["v1", "v2"] {
        let decide = |strength| {
            let state = fixture(
                vec![
                    unit("artillery", 0, [0, 0], 10),
                    unit("infantry", 1, [2, 0], strength),
                ],
                0,
                false,
            );
            let mut planner = ai(player);
            assert_eq!(state.observation(A).enemies[&UnitId(2)].strength, None);
            let command = planner.next(&state);
            let prior = planner.params_for(A).fog.class_strength[&1]["infantry"];
            let assumed = &planner.fog_assumptions()[0];
            assert_eq!(assumed.strength, prior);
            assert!(!assumed.remembered);
            command
        };
        assert_eq!(decide(1), decide(10));
    }
}

#[test]
fn r_mode_01_ai_difficulty_uses_core_spotting_bonus() {
    let see = |bonus| {
        let state = fixture(
            vec![
                unit("artillery", 0, [0, 0], 10),
                unit("infantry", 1, [3, 0], 10),
            ],
            bonus,
            false,
        );
        let mut planner = ai("v2");
        planner.next(&state);
        assert_eq!(state.spotting_radius(A), 2 + u32::from(bonus));
        planner
            .fog_assumptions()
            .iter()
            .any(|a| a.contact == UnitId(2))
    };
    assert!(!see(0));
    assert!(see(1));
}

#[test]
fn r_mode_01_ai_remembered_sam_threatens_a_sortie_but_hidden_sam_does_not() {
    let board = |at| {
        fixture(
            vec![
                unit("tank", 0, [at, 0], 10),
                unit("strike", 0, [0, 0], 10),
                unit("infantry", 1, [4, 0], 10),
                unit("sam_static", 1, [5, 0], 10),
            ],
            0,
            false,
        )
    };
    let hidden = board(0);
    let mut remembered = board(1);
    let sam = UnitId(4);
    assert!(remembered.observation(A).enemies.contains_key(&sam));
    remembered
        .apply(Command::Move {
            unit: ART,
            path: vec![Hex::new(0, 0)],
        })
        .unwrap();
    let view = remembered.observation(A);
    assert!(!view.enemies.contains_key(&sam) && view.last_known.contains_key(&sam));
    let forecast = |s: &GameState| {
        s.planning_estimate(&s.observation(A), |c, _| Some(c.strength.unwrap_or(8)))
            .forecast_air_strike(STRIKE, TARGET)
            .unwrap()
    };
    assert!(forecast(&hidden).umbrella.fire.is_empty());
    assert_eq!(forecast(&remembered).umbrella.fire.len(), 1);
    let projected = remembered.planning_estimate(&view, |_, _| Some(8));
    assert!(projected.forecast_air_strike(STRIKE, sam).is_err());
    let mut planner = ai("v2");
    planner.next(&remembered);
    assert!(planner
        .fog_assumptions()
        .iter()
        .any(|a| a.contact == sam && a.remembered));
}
