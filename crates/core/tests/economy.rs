//! R-ECO-01..03, R-SUP-03: income, reinforcement, purchases.

mod common;

use ceasefire_core::game::{
    CityValue, Command, Event, GameState, Objective, ScheduledIncome, UnitId,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::{EconomyError, RuleError};

use common::scenario::{board, setup, start, unit, A, B};

fn mpp(s: &GameState) -> u32 {
    s.side(A).unwrap().mpp
}

fn end_turn(s: &mut GameState) {
    s.apply(Command::EndPhase).unwrap();
    s.apply(Command::EndPhase).unwrap();
}

fn reinforce(s: &mut GameState, id: u32, steps: u8, elite: bool) -> Result<Vec<Event>, RuleError> {
    s.apply(Command::Reinforce {
        unit: UnitId(id),
        steps,
        elite,
    })
}

fn refused(r: Result<Vec<Event>, RuleError>) -> EconomyError {
    match r {
        Err(RuleError::IllegalEconomy(e)) => e,
        other => panic!("expected an economy refusal, got {other:?}"),
    }
}

#[test]
fn r_eco_01_income_base_cities_and_airlift() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[0].base_income = 35;
    // (2,0): 2 AP from the source → supply 9.
    sc.cities = vec![
        CityValue {
            hex: Hex::new(2, 0),
            value: 10,
        },
        CityValue {
            hex: Hex::new(2, 1),
            value: 5,
        },
        // Enemy-held city brings nothing.
        CityValue {
            hex: Hex::new(4, 0),
            value: 10,
        },
    ];
    sc.scheduled_income = vec![ScheduledIncome {
        side: A,
        from_turn: 2,
        until_turn: None,
        amount: 15,
    }];
    let mut s = start(sc);
    // 35 + round_half_up((10·9 + 5·9) / 10) = 35 + round(13.5) = 49
    assert_eq!(mpp(&s), 49);
    end_turn(&mut s);
    assert_eq!(mpp(&s), 49 + 49 + 15, "airlift from turn 2");
}

/// The income of `r_eco_01_income_base_cities_and_airlift` on turn 1 (49)
/// with side A's difficulty bonus.
fn income_with_bonus(pct: i16) -> u32 {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[0].base_income = 35;
    sc.sides[0].income_bonus_pct = pct;
    sc.cities = vec![
        CityValue {
            hex: Hex::new(2, 0),
            value: 10,
        },
        CityValue {
            hex: Hex::new(2, 1),
            value: 5,
        },
    ];
    mpp(&start(sc))
}

/// GDD section 16: difficulty is the AI's MPP bonus, applied to the whole
/// R-ECO-01 income and rounded half up: 49 × 0,8 = 39,2 → 39.
#[test]
fn r_eco_01_ai_income_bonus_minus_20() {
    assert_eq!(income_with_bonus(-20), 39);
}

#[test]
fn r_eco_01_ai_income_bonus_zero() {
    assert_eq!(income_with_bonus(0), 49);
}

/// 49 × 1,5 = 73,5 → 74 (half up).
#[test]
fn r_eco_01_ai_income_bonus_plus_50() {
    assert_eq!(income_with_bonus(50), 74);
}

/// −100% leaves no income; below −100 the game is not created.
#[test]
fn r_eco_01_ai_income_bonus_bounds() {
    assert_eq!(income_with_bonus(-100), 0);
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[1].income_bonus_pct = -101;
    assert!(GameState::new(std::sync::Arc::new(common::data()), sc).is_err());
}

/// R-ECO-01, GDD section 16: new-game options write the bonus into the side;
/// an unknown side is refused.
#[test]
fn r_eco_01_ai_income_bonus_new_game_options() {
    use ceasefire_core::game::NewGameOptions;
    let mut o = NewGameOptions::default();
    o.income_bonus_pct.insert(1, 25);
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    o.apply(&mut sc).unwrap();
    assert_eq!(sc.sides[1].income_bonus_pct, 25);
    assert_eq!(sc.sides[0].income_bonus_pct, 0);
    o.income_bonus_pct.insert(7, 10);
    assert!(o.apply(&mut sc).is_err());
}

/// Objective `income` (GDD section 14, scenario 9): MPP each own phase to
/// the side holding the hex, flat — not scaled by supply; nothing to the other side.
#[test]
fn r_eco_01_objective_income_while_held() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![unit("mech", B, Hex::new(3, 0))]);
    sc.objectives = vec![
        Objective {
            hex: Hex::new(2, 2), // A's, supply below 10
            nm_value: 5,
            vp: 0,
            income: 7,
        },
        Objective {
            hex: Hex::new(4, 0), // B's
            nm_value: 5,
            vp: 0,
            income: 4,
        },
    ];
    let mut s = start(sc);
    assert_eq!(mpp(&s), 7, "A holds one field");
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(s.side(B).unwrap().mpp, 4, "B holds the other");
    s.apply(Command::EndPhase).unwrap();
    assert_eq!(mpp(&s), 14);
}

#[test]
fn r_sup_03_reinforcement_full_supply() {
    let (map, control) = board();
    let mut u = unit("infantry", A, Hex::new(1, 0));
    u.strength = 5;
    u.exp = 100;
    let mut sc = setup(map, control, vec![u]);
    sc.sides[0].mpp = 100;
    let mut s = start(sc);
    assert_eq!(s.unit(UnitId(1)).unwrap().supply, 10);

    assert_eq!(
        s.reinforce_cost(UnitId(1), 3, false),
        Ok(21),
        "3 × 10% of 70"
    );
    reinforce(&mut s, 1, 3, false).unwrap();
    let x = s.unit(UnitId(1)).unwrap();
    assert_eq!((x.strength, x.exp), (8, 62), "1 star × 5/8 → 0.62 star");
    assert_eq!(mpp(&s), 79);
    assert_eq!(
        refused(reinforce(&mut s, 1, 1, false)),
        EconomyError::StepLimit
    );
}

#[test]
fn r_sup_03_reinforcement_bands_and_elite() {
    let (map, mut control) = board();
    // A pocket at (5,0) with no supply path: unit supply 8 → 5 → 2 → 0.
    control.insert(Hex::new(5, 0), A);
    let mut u = unit("infantry", A, Hex::new(5, 0));
    u.strength = 4;
    u.exp = 200;
    let mut sc = setup(map, control, vec![u]);
    sc.sides[0].mpp = 200;
    let mut s = start(sc);
    assert_eq!(s.unit(UnitId(1)).unwrap().supply, 5);
    assert_eq!(s.reinforce_cost(UnitId(1), 2, false), Ok(21), "×1.5");
    assert_eq!(
        s.reinforce_cost(UnitId(1), 2, true),
        Ok(25),
        "elite: 25.2 → 25"
    );
    assert_eq!(
        refused(reinforce(&mut s, 1, 3, false)),
        EconomyError::StepLimit
    );
    reinforce(&mut s, 1, 2, true).unwrap();
    assert_eq!(
        s.unit(UnitId(1)).unwrap().exp,
        200,
        "elite keeps experience"
    );

    end_turn(&mut s);
    assert_eq!(s.unit(UnitId(1)).unwrap().supply, 2);
    assert_eq!(s.reinforce_cost(UnitId(1), 1, false), Ok(14), "×2");
    assert_eq!(
        refused(reinforce(&mut s, 1, 2, false)),
        EconomyError::StepLimit
    );

    end_turn(&mut s);
    assert_eq!(s.unit(UnitId(1)).unwrap().supply, 0);
    assert_eq!(
        refused(reinforce(&mut s, 1, 1, false)),
        EconomyError::NoSupply
    );
}

#[test]
fn r_eco_02_reinforcement_limits() {
    let (map, control) = board();
    let mut weak = unit("infantry", A, Hex::new(1, 0));
    weak.strength = 5;
    let units = vec![weak, unit("tank", A, Hex::new(1, 1))];
    let mut sc = setup(map, control, units);
    sc.sides[0].mpp = 10;
    let mut s = start(sc);
    assert_eq!(
        refused(reinforce(&mut s, 2, 1, false)),
        EconomyError::FullStrength
    );
    assert_eq!(
        refused(reinforce(&mut s, 1, 2, false)),
        EconomyError::NotEnoughMpp
    );
    assert_eq!(
        refused(reinforce(&mut s, 1, 0, false)),
        EconomyError::ZeroSteps
    );
    s.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(1, -1)],
    })
    .unwrap();
    assert_eq!(
        refused(reinforce(&mut s, 1, 1, false)),
        EconomyError::UnitActed
    );
}

#[test]
fn r_eco_03_purchase_limit_and_arrival() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![]);
    sc.sides[0].mpp = 250;
    sc.sides[0].purchase_limits.insert("tank".into(), 1);
    let mut s = start(sc);

    let events = s
        .apply(Command::Purchase {
            class: "tank".into(),
            at: None,
        })
        .unwrap();
    assert_eq!(
        events,
        vec![Event::Purchased {
            side: A,
            class: "tank".into(),
            cost: 105,
            arrives_turn: 3,
            at: None,
        }]
    );
    assert_eq!(mpp(&s), 145);
    let limit = s.apply(Command::Purchase {
        class: "tank".into(),
        at: None,
    });
    assert_eq!(refused(limit), EconomyError::PurchaseLimit);
    let no_limit = s.apply(Command::Purchase {
        class: "mech".into(),
        at: None,
    });
    assert_eq!(
        refused(no_limit),
        EconomyError::PurchaseLimit,
        "not in the scenario limits"
    );

    end_turn(&mut s);
    assert!(s.units().next().is_none(), "turn 2: still on the way");
    end_turn(&mut s);
    let tank = s.units().next().expect("arrived on turn 3");
    assert_eq!(
        (tank.class.as_str(), tank.hex, tank.strength),
        ("tank", Hex::new(0, 0), 10)
    );
    assert_eq!(tank.ap_halves, 10, "refreshed in the arrival phase");
    assert_eq!(s.side(A).unwrap().purchased.get("tank"), Some(&1));
}

#[test]
fn r_eco_02_arrival_waits_for_a_free_source() {
    let (map, control) = board();
    let mut sc = setup(map, control, vec![unit("infantry", A, Hex::new(0, 0))]);
    sc.sides[0].mpp = 100;
    sc.sides[0].purchase_limits.insert("mech".into(), 1);
    let mut s = start(sc);
    s.apply(Command::Purchase {
        class: "mech".into(),
        at: None,
    })
    .unwrap();
    end_turn(&mut s);
    s.apply(Command::EndPhase).unwrap();
    let events = s.apply(Command::EndPhase).unwrap();
    assert!(events.contains(&Event::ArrivalDelayed {
        side: A,
        class: "mech".into(),
    }));
    assert_eq!(s.arrivals().len(), 1);
    s.apply(Command::Move {
        unit: UnitId(1),
        path: vec![Hex::new(1, 0)],
    })
    .unwrap();
    end_turn(&mut s);
    assert!(s
        .units()
        .any(|u| u.class == "mech" && u.hex == Hex::new(0, 0)));
}

/// R-ECO-02, R-HQ-01 (decision 2026-12-01): a bought unit takes the side's
/// nation when the side has exactly one; with several nations it has none.
fn bought_nation(nations: &[&str]) -> Option<String> {
    let (map, control) = board();
    let mut units = Vec::new();
    for (i, n) in nations.iter().enumerate() {
        let mut u = unit("infantry", A, Hex::new(1 + i as i32, 0));
        u.nation = Some((*n).to_owned());
        units.push(u);
    }
    let mut sc = setup(map, control, units);
    sc.sides[0].mpp = 100;
    sc.sides[0].purchase_limits.insert("mech".into(), 1);
    let mut s = start(sc);
    s.apply(Command::Purchase {
        class: "mech".into(),
        at: None,
    })
    .unwrap();
    end_turn(&mut s);
    end_turn(&mut s);
    let bought = s.units().find(|u| u.class == "mech").expect("arrived");
    bought.nation.clone()
}

#[test]
fn r_eco_02_bought_unit_takes_the_only_nation() {
    assert_eq!(bought_nation(&["israel", "israel"]), Some("israel".into()));
}

#[test]
fn r_eco_02_bought_unit_without_nation_when_the_side_has_several() {
    assert_eq!(bought_nation(&["egypt", "jordan"]), None);
}

/// A's infantry of `strength` at (1,0) in full supply (10) and another in a
/// pocket at (5,0) (supply 5 at the start), MPP to spare; `cap` switches the
/// variant `reinforce_supply_cap`.
fn capped(strength: u8, cap: bool) -> GameState {
    let (map, mut control) = board();
    control.insert(Hex::new(5, 0), A);
    let mut full = unit("infantry", A, Hex::new(1, 0));
    full.strength = strength;
    let mut pocket = unit("infantry", A, Hex::new(5, 0));
    pocket.strength = strength;
    let mut sc = setup(map, control, vec![full, pocket]);
    sc.sides[0].mpp = 500;
    sc.variants.insert("reinforce_supply_cap".into(), cap);
    start(sc)
}

/// R-ECO-02, R-SUP-03 (SC adaptation, designer 2026-12-06): with the
/// variant `reinforce_supply_cap` a unit is reinforced at most to its band's
/// `strength_cap` — 10 at supply 7–10, 8 at 4–6, 6 at 1–3.
#[test]
fn r_eco_02_reinforce_cap_by_supply_band() {
    let bands: Vec<_> = common::data()
        .rules
        .economy
        .reinforce_bands
        .iter()
        .map(|b| (b.min_supply, b.strength_cap))
        .collect();
    assert_eq!(bands, vec![(7, Some(10)), (4, Some(8)), (1, Some(6))]);

    let mut s = capped(7, true);
    assert_eq!(s.unit(UnitId(2)).unwrap().supply, 5);
    // Supply 5: up to 8.
    assert_eq!(
        refused(reinforce(&mut s, 2, 2, false)),
        EconomyError::SupplyCap
    );
    reinforce(&mut s, 2, 1, false).unwrap();
    assert_eq!(s.unit(UnitId(2)).unwrap().strength, 8);
    // Supply 10: up to full strength, as without the variant.
    reinforce(&mut s, 1, 3, false).unwrap();
    assert_eq!(s.unit(UnitId(1)).unwrap().strength, 10);

    // Supply 2 (a turn later): up to 6.
    let mut s = capped(5, true);
    end_turn(&mut s);
    assert_eq!(s.unit(UnitId(2)).unwrap().supply, 2);
    reinforce(&mut s, 2, 1, false).unwrap();
    assert_eq!(s.unit(UnitId(2)).unwrap().strength, 6);
    end_turn(&mut s);
    assert_eq!(
        refused(reinforce(&mut s, 2, 1, false)),
        EconomyError::NoSupply,
        "supply 0 now"
    );
}

/// R-ECO-02: by default the cap is off (only the band's steps and full
/// strength) and a step costs 10% of the unit.
#[test]
fn r_eco_02_reinforce_cap_off_by_default() {
    let data = common::data();
    assert!(!data.rules.variants.reinforce_supply_cap);
    assert_eq!(data.rules.economy.reinforce_cost_pct, 10);
    let mut s = capped(7, false);
    reinforce(&mut s, 2, 2, false).unwrap();
    assert_eq!(s.unit(UnitId(2)).unwrap().strength, 9, "supply 5, no cap");
}
