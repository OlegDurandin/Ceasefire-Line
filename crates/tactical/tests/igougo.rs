//! T-TURN-01/02, T-COMBAT-02, T-LOS-02 under IGOUGO with overwatch — the
//! default turn order since the designer's decision of 2026-12-06: a turn is
//! the attacker's phase (all its units act), then the defender's.

mod common;

use ceasefire_core::tactical::Role;
use ceasefire_tactical::battle::TurnMode;
use ceasefire_tactical::{Action, TacCommand, TacEvent};
use common::*;

fn act(unit: u32, action: Action) -> TacCommand {
    TacCommand::Act {
        unit,
        support: None,
        action,
    }
}

fn wait(unit: u32) -> TacCommand {
    act(unit, Action::Wait)
}

/// T-TURN-01: IGOUGO is the default; the attacker's phase — each of its
/// units once — then the defender's; then the next turn.
#[test]
fn t_turn_01_igougo_is_the_default_and_plays_by_phases() {
    assert_eq!(TurnMode::default(), TurnMode::IgougoOverwatch);
    let mut b = battle(
        vec![
            unit(1, Role::Attacker, "tank_bn", 3, 2, 12),
            unit(2, Role::Attacker, "tank_bn", 3, 3, 12),
            unit(3, Role::Defender, "inf_bn", 3, 4, 2),
            unit(4, Role::Defender, "inf_bn", 3, 6, 2),
        ],
        TurnMode::default(),
    );
    assert_eq!((b.turn, b.active), (1, Role::Attacker));
    b.apply(wait(1)).unwrap();
    assert_eq!(b.active, Role::Attacker, "the phase goes on");
    assert!(b.apply(wait(1)).is_err(), "one action per unit and phase");
    assert!(b.apply(wait(3)).is_err(), "not the defender's phase yet");
    b.apply(wait(2)).unwrap();
    assert_eq!(
        (b.turn, b.active),
        (1, Role::Defender),
        "the defender's phase"
    );
    b.apply(wait(4)).unwrap();
    b.apply(wait(3)).unwrap();
    assert_eq!((b.turn, b.active), (2, Role::Attacker), "next turn");
}

/// T-TURN-01: «Конец фазы» (`Pass`) ends the side's phase at once — the
/// units that have not acted do nothing; there is no one-pass-per-turn limit.
#[test]
fn t_turn_01_igougo_pass_ends_the_phase() {
    let mut b = battle(
        vec![
            unit(1, Role::Attacker, "tank_bn", 3, 2, 12),
            unit(2, Role::Attacker, "tank_bn", 3, 3, 12),
            unit(3, Role::Defender, "inf_bn", 3, 4, 2),
        ],
        TurnMode::IgougoOverwatch,
    );
    b.apply(wait(1)).unwrap();
    let ev = b.apply(TacCommand::Pass).unwrap();
    assert!(ev.contains(&TacEvent::Passed {
        role: Role::Attacker
    }));
    assert_eq!(b.active, Role::Defender);
    assert!(b.apply(wait(2)).is_err(), "its phase is over");
    b.apply(TacCommand::Pass).unwrap();
    assert_eq!((b.turn, b.active), (2, Role::Attacker));
    b.apply(TacCommand::Pass).unwrap();
    assert_eq!(b.active, Role::Defender, "a pass again in the next turn");
}

/// T-TURN-02: overwatch set in the defender's phase stays through the
/// attacker's next phase, fires once at the first mover in sight and range,
/// and lapses when the defender's own phase begins.
#[test]
fn t_turn_02_igougo_overwatch_lasts_through_the_enemy_phase() {
    let mut b = battle(
        vec![
            unit(1, Role::Attacker, "tank_bn", 3, 4, 12),
            unit(2, Role::Attacker, "tank_bn", 3, 8, 12),
            unit(3, Role::Defender, "tank_bn", 3, 4, 8),
            unit(4, Role::Defender, "inf_bn", 3, 0, 0),
        ],
        TurnMode::IgougoOverwatch,
    );
    b.apply(TacCommand::Pass).unwrap();
    b.apply(act(3, Action::Overwatch)).unwrap();
    b.apply(act(4, Action::Overwatch)).unwrap();
    assert_eq!((b.turn, b.active), (2, Role::Attacker));
    assert!(
        b.unit(3).unwrap().overwatch,
        "kept into the attacker's phase"
    );
    let ev = b
        .apply(act(
            1,
            Action::Move {
                path: vec![hex(4, 11), hex(4, 10)],
            },
        ))
        .unwrap();
    let shots: Vec<u32> = ev
        .iter()
        .filter_map(|e| match e {
            TacEvent::Fired {
                shooter: 3, hits, ..
            } => Some(*hits),
            _ => None,
        })
        .collect();
    assert_eq!(shots.len(), 1, "fires once: {ev:?}");
    assert!(!b.unit(3).unwrap().overwatch, "spent");
    // T-LOS-02: a shot in the enemy's phase reveals to the end of that phase.
    assert!(b.visible_to(Role::Attacker, b.unit(3).unwrap()));
    // The unseen watcher keeps its overwatch through the attacker's phase…
    assert!(b.unit(4).unwrap().overwatch);
    b.apply(wait(2)).unwrap();
    // …and loses it when its own phase begins.
    assert_eq!(b.active, Role::Defender);
    assert!(!b.unit(4).unwrap().overwatch, "lapses at its own phase");
}

/// T-COMBAT-02: under IGOUGO suppression lasts to the end of the unit's next
/// own phase: hit in the enemy's phase — to the end of its coming phase; hit
/// in its own phase (overwatch, a failed assault) — to the end of the next.
#[test]
fn t_combat_02_igougo_suppression_lasts_to_the_end_of_the_own_phase() {
    let mut b = battle(
        vec![
            unit(1, Role::Attacker, "tank_bn", 3, 2, 12),
            unit(2, Role::Attacker, "tank_bn", 3, 3, 12),
            unit(3, Role::Defender, "inf_bn", 3, 4, 2),
            unit(4, Role::Defender, "inf_bn", 3, 6, 2),
        ],
        TurnMode::IgougoOverwatch,
    );
    // Hit in the attacker's phase.
    b.units.get_mut(&3).unwrap().suppressed = true;
    b.apply(TacCommand::Pass).unwrap();
    assert!(
        b.apply(act(3, Action::Overwatch)).is_err(),
        "suppressed in its phase"
    );
    b.apply(wait(3)).unwrap();
    assert!(
        b.unit(3).unwrap().suppressed,
        "to the end of the phase, not of the action"
    );
    // Hit in its own phase (as by overwatch fire).
    {
        let u = b.units.get_mut(&4).unwrap();
        u.suppressed = true;
        u.hit_in_own_phase = true;
    }
    b.apply(wait(4)).unwrap();
    assert_eq!((b.turn, b.active), (2, Role::Attacker));
    assert!(!b.unit(3).unwrap().suppressed, "lifted at its phase's end");
    assert!(b.unit(4).unwrap().suppressed, "hit in its own phase: kept");
    b.apply(TacCommand::Pass).unwrap();
    assert!(b.apply(act(4, Action::Overwatch)).is_err());
    b.apply(TacCommand::Pass).unwrap();
    assert!(
        !b.unit(4).unwrap().suppressed,
        "lifted at the end of its next phase"
    );
}

/// T-LOS-02, T-LOS-03: a shot in the own phase reveals the shooter to the
/// end of the enemy's next phase (the ambusher can be answered there), and
/// no longer.
#[test]
fn t_los_02_igougo_reveal_lasts_to_the_end_of_the_enemy_phase() {
    let mut at = unit(3, Role::Defender, "at_co", 2, 4, 7);
    at.entrench = 2;
    let mut b = battle(
        vec![
            unit(1, Role::Attacker, "tank_bn", 3, 4, 10),
            unit(4, Role::Defender, "inf_bn", 3, 0, 0),
        ]
        .into_iter()
        .chain([at])
        .collect(),
        TurnMode::IgougoOverwatch,
    );
    // The entrenched AT company 3 hexes away is not seen.
    assert!(!b.visible_to(Role::Attacker, b.unit(3).unwrap()));
    b.apply(TacCommand::Pass).unwrap();
    let ev = b.apply(act(3, Action::Fire { target: 1 })).unwrap();
    assert!(
        ev.iter().any(|e| matches!(
            e,
            TacEvent::Fired {
                shooter: 3,
                ambush: true,
                ..
            }
        )),
        "an ambush: {ev:?}"
    );
    b.apply(TacCommand::Pass).unwrap();
    assert_eq!((b.turn, b.active), (2, Role::Attacker));
    assert!(
        b.visible_to(Role::Attacker, b.unit(3).unwrap()),
        "revealed through the attacker's phase"
    );
    b.apply(TacCommand::Pass).unwrap();
    assert_eq!(b.active, Role::Defender);
    assert!(
        !b.visible_to(Role::Attacker, b.unit(3).unwrap()),
        "hidden again from the defender's next phase"
    );
}
