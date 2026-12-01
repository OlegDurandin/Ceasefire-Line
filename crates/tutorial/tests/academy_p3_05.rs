//! R-ACAD-01/R-TUT-05: defensive victory without player attacks.
mod common;
use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::{solution, Grade};
use common::{lesson, read, root};
const ID: &str = "academy_05_slovenia91";
#[test]
fn r_tut_05_slovenia91_wins_without_any_player_attack() {
    let (mut s, l, sol) = lesson(ID);
    let raw = read(&root().join("scenarios").join(ID).join("scenario.json"));
    let mut ai = common::ai(&raw, 1991);
    let r = solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |_, _, m| {
            assert!(
                !matches!(
                    m,
                    ceasefire_tutorial::Move::Attack { .. }
                        | ceasefire_tutorial::Move::Bombard { .. }
                        | ceasefire_tutorial::Move::Ai
                ),
                "the player never attacks or delegates an attack"
            );
            if let ceasefire_tutorial::Move::Command(c) = m {
                assert!(!matches!(
                    c,
                    Command::Attack { .. } | Command::Bombard { .. } | Command::AirStrike { .. }
                ));
            }
        },
        |_, _| {},
    )
    .expect("solution");
    assert!(r.finished);
    assert_eq!(r.result.unwrap().grade, Grade::Excellent);
    assert!(
        s.units().any(|u| u.side.0 == 1),
        "victory does not require destroying the opposing army"
    );
}
#[test]
fn r_move_03_slovenia91_blockade_and_defensive_forecast() {
    let (mut s, _, _) = lesson(ID);
    let dest = offset_to_axial([5, 6]);
    let path = s.path_to(UnitId(1), dest).unwrap().unwrap();
    s.apply(Command::Move {
        unit: UnitId(1),
        path,
    })
    .unwrap();
    s.apply(Command::EndPhase).unwrap();
    let holds = 1. - ceasefire_tutorial::chance::vacate_chance(&s, UnitId(5), UnitId(1)).unwrap();
    assert!(holds >= 0.9, "opening defensive hold: {holds}");
    assert!(
        s.unit(UnitId(5)).unwrap().supply <= 2,
        "the column is cut off from its source"
    );
    let a = s.unit(UnitId(5)).unwrap().hex;
    let b = offset_to_axial([5, 5]);
    assert!(s.zoc_against(ceasefire_core::side::SideId(1)).contains(&a));
    assert!(s.zoc_against(ceasefire_core::side::SideId(1)).contains(&b));
    let error = s
        .apply(Command::Move {
            unit: UnitId(5),
            path: vec![b],
        })
        .expect_err("direct ZOC-to-ZOC movement refused");
    assert!(matches!(
        error,
        ceasefire_core::error::RuleError::IllegalMove {
            reason: ceasefire_core::error::MoveError::ZocToZoc,
            ..
        }
    ));
}
