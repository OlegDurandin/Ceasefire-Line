//! SC third-pass adaptations (designer decision 2026-12-06): new rules as
//! variants and parameters, each keeping the old behaviour by default.

mod common;

use ceasefire_core::hex::Hex;
use ceasefire_core::map::HexCell;
use ceasefire_core::supply::SupplySource;

use common::scenario::{board, setup, start, unit, A, B};

/// Every new switch is off and every new parameter keeps the GDD rule.
#[test]
fn sc_adaptations_defaults_unchanged() {
    let data = common::data();
    let r = &data.rules;
    assert!(!r.variants.reinforce_supply_cap, "R-ECO-02 cap off");
    assert_eq!(r.economy.reinforce_cost_pct, 10, "R-ECO-02 10% per step");
    assert_eq!(r.national_morale.encircled_max_supply, 0, "R-NM-01");
    assert!(!r.variants.port_enemy_cap, "R-SUP-01/R-NAV-02 off");
    let (map, control) = board();
    let s = start(setup(map, control, vec![]));
    let v = s.variants();
    assert!(!v.reinforce_supply_cap && !v.port_enemy_cap);
}

/// A's only source: a port at (2,1) of value 10; `enemy` puts B's infantry
/// next to it at (3,1). Returns A's supply in the port hex.
fn port_supply(variant: bool, enemy: bool) -> u8 {
    let (mut map, mut control) = board();
    // A coastal city at (2,1) with the sea at (2,2).
    let port = Hex::new(2, 1);
    map.insert(port, HexCell::new("city"));
    map.insert(Hex::new(2, 2), HexCell::new("sea"));
    control.remove(&Hex::new(2, 2));
    map.add_port(port, 5).unwrap();
    let mut units = vec![unit("infantry", A, Hex::new(1, 0))];
    if enemy {
        units.push(unit("infantry", B, Hex::new(3, 1)));
    }
    let mut sc = setup(map, control, units);
    sc.sources = vec![SupplySource {
        hex: port,
        value: 10,
    }];
    sc.variants.insert("port_enemy_cap".into(), variant);
    start(sc).hex_supply(A).unwrap().get(port)
}

/// R-SUP-01, R-NAV-02 (SC adaptation, designer 2026-12-06): with the
/// variant `port_enemy_cap` a port's supply source with an enemy ground unit
/// next to it gives at most `isolated_source_cap` (3), as a cut-off source;
/// without the enemy, or with the variant off, it gives its full value.
#[test]
fn r_sup_01_port_adjacent_enemy_cap() {
    let cap = common::data().rules.supply.isolated_source_cap;
    assert_eq!(cap, 3);
    assert_eq!(port_supply(true, true), cap);
    assert_eq!(port_supply(true, false), 10);
    assert_eq!(port_supply(false, true), 10, "off by default");
}
