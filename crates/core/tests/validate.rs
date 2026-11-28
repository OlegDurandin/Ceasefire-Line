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
