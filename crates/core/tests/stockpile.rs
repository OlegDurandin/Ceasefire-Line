//! R-SUP-01 `stockpile` (designer decision 2026-11-28):
//! a cut-off source holds out on its stores for K phases of its owner.

mod common;

use ceasefire_core::game::{Command, Event, GameState, ScenarioSetup, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::supply::SupplySource;

use common::scenario::{board, setup, start, unit, A, B};

/// A's source 8 at `island` in B's territory (cut off from A's source 10 at
/// (0,0)), with `stockpile` phases of stores, and `units` on the board.
fn island(
    island: Hex,
    stockpile: Option<u8>,
    units: Vec<ceasefire_core::game::UnitSetup>,
) -> ScenarioSetup {
    let (map, mut control) = board();
    control.insert(island, A);
    let mut sc = setup(map, control, units);
    sc.sources.push(SupplySource {
        hex: island,
        value: 8,
    });
    if let Some(k) = stockpile {
        sc.stockpiles.insert(island, k);
    }
    sc
}

/// End A's and B's phases: the next A phase starts.
fn next_own_phase(s: &mut GameState) -> Vec<Event> {
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap()
}

fn supply_at(s: &GameState, hex: Hex) -> u8 {
    s.hex_supply(A).unwrap().get(hex)
}

const ISLAND: Hex = Hex::new(5, 2);

#[test]
fn r_sup_01_stockpile_holds_k_phases_then_capped_at_3() {
    let mut s = start(island(ISLAND, Some(2), vec![]));
    // A's first phase spent one phase of stores.
    assert_eq!(s.source(ISLAND).map(|v| v.stockpile), Some(1));
    assert_eq!(supply_at(&s, ISLAND), 8, "phase 1 on the stores");
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(supply_at(&s, ISLAND), 8, "still on the stores in B's phase");
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(supply_at(&s, ISLAND), 8, "phase 2 on the stores");
    assert_eq!(s.source(ISLAND).map(|v| v.stockpile), Some(0));
    let events = next_own_phase(&mut s);
    assert_eq!(supply_at(&s, ISLAND), 3, "stores spent: capped at 3");
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::SourceStockpileUsed { .. })));
    next_own_phase(&mut s);
    assert_eq!(supply_at(&s, ISLAND), 3);
}

#[test]
fn r_sup_01_stockpile_absent_keeps_the_old_behaviour() {
    let s = start(island(ISLAND, None, vec![]));
    assert_eq!(supply_at(&s, ISLAND), 3, "no stockpile: capped at once");
    assert_eq!(s.source(ISLAND).map(|v| v.stockpile), Some(0));
}

#[test]
fn r_sup_01_stockpile_siege_does_not_lower_it_during_the_stores() {
    // Two B infantry brigades of strength 10 next to the island.
    let units = vec![
        unit("infantry", B, Hex::new(6, 2)),
        unit("infantry", B, Hex::new(5, 3)),
    ];
    let mut s = start(island(ISLAND, Some(2), units));
    assert_eq!(s.source(ISLAND).map(|v| v.current), Some(8));
    next_own_phase(&mut s);
    assert_eq!(s.source(ISLAND).map(|v| v.current), Some(8), "siege waits");
    let events = next_own_phase(&mut s);
    assert_eq!(
        s.source(ISLAND).map(|v| v.current),
        Some(7),
        "siege after the stores"
    );
    assert!(events
        .iter()
        .any(|e| matches!(e, Event::SourceBesieged { value: 7, .. })));
    assert_eq!(supply_at(&s, ISLAND), 3);
}

/// The island (4,0) links to A's territory through (3,0); A's tank opens the
/// corridor for a phase, B's infantry closes it again.
#[test]
fn r_sup_01_stockpile_not_restored_after_a_temporary_corridor() {
    let island_hex = Hex::new(4, 0);
    let units = vec![
        unit("tank", A, Hex::new(2, 0)),
        unit("infantry", B, Hex::new(3, 1)),
    ];
    let mut s = start(island(island_hex, Some(3), units));
    let tank = UnitId(1);
    let infantry = UnitId(2);
    assert_eq!(s.source(island_hex).map(|v| v.stockpile), Some(2));
    next_own_phase(&mut s);
    assert_eq!(s.source(island_hex).map(|v| v.stockpile), Some(1));
    // A2: the tank takes (3,0) — the corridor opens.
    s.apply(Command::Move {
        unit: tank,
        path: vec![Hex::new(3, 0)],
    })
    .unwrap();
    next_own_phase(&mut s);
    // A3: linked, no stores spent, the stockpile stays.
    let src = s.source(island_hex).unwrap();
    assert_eq!((src.stockpile, src.stocked), (1, false));
    assert_eq!(supply_at(&s, island_hex), 8);
    // The tank leaves; B's infantry retakes (3,0).
    s.apply(Command::Move {
        unit: tank,
        path: vec![Hex::new(2, 0)],
    })
    .unwrap();
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::Move {
        unit: infantry,
        path: vec![Hex::new(3, 0)],
    })
    .unwrap();
    s.apply(Command::EndPhase).unwrap();
    // A4: cut off again — the last phase of stores, not a fresh K.
    let src = s.source(island_hex).unwrap();
    assert_eq!((src.stockpile, src.stocked), (0, true));
    assert_eq!(supply_at(&s, island_hex), 8);
    next_own_phase(&mut s);
    assert_eq!(supply_at(&s, island_hex), 3, "A5: stores spent");
}

#[test]
fn r_sup_01_stockpile_lost_with_the_source() {
    let units = vec![unit("infantry", B, Hex::new(5, 1))];
    let mut s = start(island(ISLAND, Some(4), units));
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::Move {
        unit: UnitId(1),
        path: vec![ISLAND],
    })
    .unwrap();
    let src = s.source(ISLAND).unwrap();
    assert_eq!((src.stockpile, src.stocked), (0, false));
}

#[test]
fn r_sup_01_stockpile_state_serialises() {
    let mut s = start(island(ISLAND, Some(4), vec![]));
    let src = s.source(ISLAND).unwrap();
    let json = serde_json::to_string(&src).unwrap();
    assert_eq!(
        json,
        r#"{"base":8,"current":8,"stockpile":3,"stocked":true}"#
    );
    assert_eq!(
        serde_json::from_str::<ceasefire_core::game::SourceState>(&json).unwrap(),
        src
    );
    // Without stores the old form.
    for _ in 0..4 {
        next_own_phase(&mut s);
    }
    let src = s.source(ISLAND).unwrap();
    let json = serde_json::to_string(&src).unwrap();
    assert_eq!(json, r#"{"base":8,"current":8}"#);
}

#[test]
fn r_sup_01_stockpile_loaded_from_the_scenario() {
    use ceasefire_core::scenario::load_scenario;
    // «Голаны-67» with stores in Kuneitra (source (7,6), value 6); the
    // «Котёл у Велена» data this test read was removed (designer 2026-11-30).
    let mut sc: serde_json::Value =
        serde_json::from_str(common::data_str("scenarios/golan67/scenario.json")).unwrap();
    let kuneitra = sc["sources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["hex"] == serde_json::json!([7, 6]))
        .expect("Kuneitra is a source");
    kuneitra["stockpile"] = serde_json::json!(4);
    let map = common::data_str("scenarios/golan67/map.json");
    let setup = load_scenario(&sc.to_string(), map, None).expect("scenario parses");
    let kuneitra = ceasefire_core::scenario::offset_to_axial([7, 6]);
    assert_eq!(setup.stockpiles.get(&kuneitra), Some(&4));
    assert_eq!(setup.stockpiles.len(), 1);
}

#[test]
fn r_sup_01_stockpile_without_a_source_is_refused() {
    let mut sc = island(ISLAND, None, vec![]);
    sc.stockpiles.insert(Hex::new(6, 3), 2);
    assert!(GameState::new(std::sync::Arc::new(common::data()), sc).is_err());
}
