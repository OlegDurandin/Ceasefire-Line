//! R-ACAD-01/R-TUT-02/R-ECO-03: independent lesson economy and military victory.
mod common;
use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::{solution, Grade};
#[test]
fn r_tut_02_croatia95_solution_uses_actual_economy_and_decision() {
    let (mut s, l, sol) = common::lesson("academy_11_croatia95");
    let raw = common::read(&common::root().join("scenarios/academy_11_croatia95/scenario.json"));
    let mut ai = common::ai(&raw, 1995);
    let r = solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |_, _, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(r.finished);
    assert_eq!(r.result.unwrap().grade, Grade::Excellent);
    assert!(s
        .decisions()
        .iter()
        .any(|d| d.decision.id == "observer_contact" && d.taken));
}
#[test]
fn r_eco_03_croatia95_transfer_reaches_northern_rear() {
    let (mut s, _, _) = common::lesson("academy_11_croatia95");
    s.apply(Command::Transfer {
        unit: UnitId(7),
        to: offset_to_axial([6, 2]),
    })
    .unwrap();
    assert_eq!(s.unit(UnitId(7)).unwrap().hex, offset_to_axial([6, 2]));
}
