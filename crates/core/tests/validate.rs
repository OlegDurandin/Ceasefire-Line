//! Scenario checks (`scenario::validate`): units, supply sources and
//! objectives on impassable hexes are errors (`sim check-data` fails on them).

mod common;

use ceasefire_core::game::Objective;
use ceasefire_core::hex::Hex;
use ceasefire_core::map::HexCell;
use ceasefire_core::scenario::{axial_to_offset, validate, ScenarioIssue};
use ceasefire_core::supply::SupplySource;

use common::scenario::{board, setup, unit, A};

#[test]
fn r_move_01_unit_source_and_objective_on_water_are_errors() {
    let (mut map, mut control) = board();
    let lake = Hex::new(4, 0);
    map.insert(lake, HexCell::new("water"));
    control.remove(&lake);
    let mut sc = setup(
        map,
        control,
        vec![unit("infantry", A, lake), unit("hq", A, Hex::new(0, 1))],
    );
    sc.sources.push(SupplySource {
        hex: lake,
        value: 5,
    });
    sc.objectives.push(Objective {
        hex: lake,
        nm_value: 5,
        vp: 10,
        income: 0,
    });
    let issues = validate(&common::data(), &sc);
    let at = axial_to_offset(lake);
    assert!(
        issues.contains(&ScenarioIssue::Impassable { unit: 0, hex: at }),
        "{issues:?}"
    );
    assert!(
        issues.contains(&ScenarioIssue::MarkerImpassable {
            what: "source",
            hex: at
        }),
        "{issues:?}"
    );
    assert!(
        issues.contains(&ScenarioIssue::MarkerImpassable {
            what: "objective",
            hex: at
        }),
        "{issues:?}"
    );
}

#[test]
fn r_move_01_clean_board_has_no_issues() {
    let (map, control) = board();
    let sc = setup(
        map,
        control,
        vec![
            unit("infantry", A, Hex::new(1, 0)),
            unit("hq", A, Hex::new(0, 1)),
        ],
    );
    assert_eq!(validate(&common::data(), &sc), vec![]);
}

/// A clean board for the R-NM-02 checks: a line unit and an HQ of side A.
fn victory_board() -> ceasefire_core::game::ScenarioSetup {
    let (map, control) = board();
    setup(
        map,
        control,
        vec![
            unit("infantry", A, Hex::new(1, 0)),
            unit("hq", A, Hex::new(0, 1)),
        ],
    )
}

#[test]
fn r_nm_02_victory_records_of_unknown_sides_are_errors() {
    use ceasefire_core::game::{ExitZone, KeyHex, StepVp, VictoryThreshold};
    use ceasefire_core::side::SideId;
    let ghost = SideId(7);
    let mut sc = victory_board();
    sc.victory.push(VictoryThreshold {
        side: ghost,
        decisive: 20,
        victory: 10,
    });
    sc.conditions.sudden_death.insert(ghost, Some(20));
    sc.conditions.vp_per_enemy_step.insert(
        ghost,
        StepVp {
            vp: 1,
            per_steps: 1,
        },
    );
    sc.conditions.exits.push(ExitZone {
        side: ghost,
        hexes: vec![Hex::new(1, 1)],
        vp_per_step: 1,
        open: false,
    });
    sc.key_hexes.push(KeyHex {
        hex: Hex::new(2, 0),
        side: ghost,
        nm_per_turn: 1,
    });
    let issues = validate(&common::data(), &sc);
    for record in [
        "victory",
        "sudden_death",
        "vp_per_enemy_step",
        "exits",
        "key_hexes",
    ] {
        assert!(
            issues.contains(&ScenarioIssue::VictoryUnknownSide { record, side: 7 }),
            "{record}: {issues:?}"
        );
    }
    assert_eq!(issues.len(), 5, "{issues:?}");
}

#[test]
fn r_nm_02_thresholds_twice_or_decisive_below_victory_are_errors() {
    use ceasefire_core::game::VictoryThreshold;
    let mut sc = victory_board();
    let t = |decisive, victory| VictoryThreshold {
        side: A,
        decisive,
        victory,
    };
    sc.victory = vec![t(30, 10), t(40, 20)];
    assert_eq!(
        validate(&common::data(), &sc),
        vec![ScenarioIssue::DuplicateVictory { side: 0 }]
    );
    // Negative thresholds are fine (the side wins while behind by less).
    sc.victory = vec![t(-5, -20)];
    assert_eq!(validate(&common::data(), &sc), vec![]);
    // Equal thresholds: every win is decisive — allowed.
    sc.victory = vec![t(10, 10)];
    assert_eq!(validate(&common::data(), &sc), vec![]);
    sc.victory = vec![t(5, 10)];
    assert_eq!(
        validate(&common::data(), &sc),
        vec![ScenarioIssue::DecisiveBelowVictory {
            side: 0,
            decisive: 5,
            victory: 10
        }]
    );
}

#[test]
fn r_nm_02_sudden_death_above_100_and_turn_order_are_errors() {
    let mut sc = victory_board();
    sc.conditions.sudden_death.insert(A, Some(101));
    sc.conditions.sudden_death.insert(common::scenario::B, None);
    sc.start_turn = 3;
    sc.last_turn = Some(2);
    let issues = validate(&common::data(), &sc);
    assert!(
        issues.contains(&ScenarioIssue::SuddenDeathOver100 {
            side: 0,
            threshold: 101
        }),
        "{issues:?}"
    );
    assert!(
        issues.contains(&ScenarioIssue::LastTurnBeforeStart {
            start_turn: 3,
            last_turn: 2
        }),
        "{issues:?}"
    );
    assert_eq!(issues.len(), 2, "{issues:?}");
}

#[test]
fn r_nm_02_exit_hexes_on_the_map_passable_and_not_neutral() {
    use ceasefire_core::game::{ExitZone, NeutralZone};
    let (mut map, mut control) = board();
    let lake = Hex::new(4, 0);
    map.insert(lake, HexCell::new("water"));
    control.remove(&lake);
    let closed = Hex::new(5, 1);
    control.remove(&closed);
    let mut sc = setup(
        map,
        control,
        vec![
            unit("infantry", A, Hex::new(1, 0)),
            unit("hq", A, Hex::new(0, 1)),
        ],
    );
    let off_map = Hex::new(40, 0);
    sc.neutral.push(NeutralZone {
        id: "n".into(),
        hexes: vec![closed],
    });
    sc.conditions.exits.push(ExitZone {
        side: A,
        hexes: vec![lake, off_map, closed, Hex::new(2, 2)],
        vp_per_step: 1,
        open: true,
    });
    let issues = validate(&common::data(), &sc);
    assert_eq!(
        issues,
        vec![
            ScenarioIssue::MarkerImpassable {
                what: "exit",
                hex: axial_to_offset(lake)
            },
            ScenarioIssue::MarkerOffMap {
                what: "exit",
                hex: axial_to_offset(off_map)
            },
            ScenarioIssue::Neutral {
                what: "exit",
                hex: axial_to_offset(closed)
            },
        ]
    );
}

#[test]
fn r_nm_02_two_markers_of_a_kind_in_one_hex_are_errors() {
    use ceasefire_core::game::{CityValue, KeyHex};
    let mut sc = victory_board();
    let at = Hex::new(2, 0);
    let objective = Objective {
        hex: at,
        nm_value: 5,
        vp: 10,
        income: 0,
    };
    sc.objectives = vec![objective, objective];
    sc.cities = vec![
        CityValue { hex: at, value: 3 },
        CityValue { hex: at, value: 5 },
    ];
    let key = KeyHex {
        hex: at,
        side: A,
        nm_per_turn: 1,
    };
    sc.key_hexes = vec![key, key];
    let issues = validate(&common::data(), &sc);
    let off = axial_to_offset(at);
    for what in ["city", "objective", "key hex"] {
        assert!(
            issues.contains(&ScenarioIssue::DuplicateMarker { what, hex: off }),
            "{what}: {issues:?}"
        );
    }
    assert_eq!(issues.len(), 3, "{issues:?}");
}

#[test]
fn r_nm_02_a_side_twice_in_sudden_death_or_step_vp_is_refused_on_load() {
    use ceasefire_core::scenario::load_scenario;
    let scenario = common::data_str("scenarios/golan67/scenario.json");
    let map = common::data_str("scenarios/golan67/map.json");
    assert!(load_scenario(scenario, map, None).is_ok());
    for (field, entry) in [
        ("sudden_death", r#"{"side": 1, "threshold": 20}"#),
        ("vp_per_enemy_step", r#"{"side": 1, "vp": 1}"#),
    ] {
        let twice = scenario.replacen(
            "\"victory\": [",
            &format!("\"{field}\": [{entry}, {entry}],\n  \"victory\": ["),
            1,
        );
        let once = scenario.replacen(
            "\"victory\": [",
            &format!("\"{field}\": [{entry}],\n  \"victory\": ["),
            1,
        );
        assert!(load_scenario(&once, map, None).is_ok(), "{field}");
        let error = load_scenario(&twice, map, None).unwrap_err().to_string();
        assert!(error.contains(field), "{field}: {error}");
    }
}
