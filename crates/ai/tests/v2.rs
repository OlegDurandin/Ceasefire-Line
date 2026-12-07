//! AI v2 (R-AI-01, R-AI-02, R-MODE-02; designer task 2026-12-01): player
//! `v2` is `ai.json` with its section `players.v2` laid over; it plays
//! deterministically and differently from v1, and v1 reads the file as before.

mod common;

use std::sync::Arc;

use ceasefire_ai::{play_phase, AiHints, AiParams, AiV1};
use ceasefire_core::data::{GameData, GameDataJson};
use ceasefire_core::game::{Command, GameState};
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

/// A whole game of `player` against itself: every command, in order.
fn game(id: &str, player: &str, seed: u64) -> Vec<Command> {
    let scenario = data_str(&format!("scenarios/{id}/scenario.json"));
    let events = format!("scenarios/{id}/events.json");
    let events = common::repo_root()
        .join("data")
        .join(&events)
        .is_file()
        .then(|| data_str(&events));
    let mut setup = load_scenario(
        scenario,
        data_str(&format!("scenarios/{id}/map.json")),
        events,
    )
    .expect("scenario parses");
    setup.seed = seed;
    let (mut s, _) = GameState::new(data(), setup).expect("game starts");
    let params = AiParams::for_player(data_str("ai.json"), player).expect("player");
    let mut ai = AiV1::new(params, AiHints::from_scenario_json(scenario).unwrap(), seed);
    let mut all = Vec::new();
    for _ in 0..40 {
        if s.outcome().is_some() {
            break;
        }
        let max = ai.max_commands();
        let r = play_phase(&mut s, |st| ai.next(st), max).expect("phase plays");
        all.extend(r.commands);
    }
    all
}

#[test]
fn r_ai_01_v2_overlay_of_ai_json() {
    let json = data_str("ai.json");
    let base = AiParams::from_json(json).unwrap();
    let v1 = AiParams::for_player(json, "v1").unwrap();
    let v2 = AiParams::for_player(json, "v2").unwrap();
    // v1 is the file as is: no v2 behaviour.
    assert_eq!(
        v1.moves.hq_min_enemy_distance,
        base.moves.hq_min_enemy_distance
    );
    assert_eq!(base.moves.hq_min_enemy_distance, 0);
    assert!(!base.v2.keep_objectives);
    assert_eq!(base.v2.refit_strength, 0);
    // v2: its section laid over, the rest kept.
    assert!(v2.v2.keep_objectives);
    assert!(v2.v2.refit_strength > 0);
    assert!(v2.v2.attacker_goal_weight > base.moves.goal_weight);
    assert_eq!(v2.moves.goal_weight, base.moves.goal_weight);
    // Difficulty levels set `attack.nm_weight` (R-MODE-02): v2 keeps the file's.
    assert_eq!(v2.attack.nm_weight, base.attack.nm_weight);
    assert_eq!(v2.pockets.min_vp, base.pockets.min_vp);
    assert!(AiParams::for_player(json, "v3").is_err());
}

#[test]
fn r_ai_02_v2_is_deterministic_and_not_v1() {
    let a = game("golan67", "v2", 11);
    let b = game("golan67", "v2", 11);
    assert_eq!(a, b, "same seed and state, same commands");
    let mut differ = false;
    for seed in 11..16 {
        if game("golan67", "v2", seed) != game("golan67", "v1", seed) {
            differ = true;
            break;
        }
    }
    assert!(differ, "v2 plays differently from v1");
}

mod garrison {
    use std::collections::BTreeMap;

    use ceasefire_ai::params::SideHints;
    use ceasefire_ai::{AiHints, AiParams, AiV1};
    use ceasefire_core::game::{
        Command, GameState, Objective, ScenarioSetup, SideState, UnitId, UnitSetup,
    };
    use ceasefire_core::hex::Hex;
    use ceasefire_core::map::{HexCell, HexMap};
    use ceasefire_core::side::SideId;
    use ceasefire_core::supply::SupplySource;
    use ceasefire_core::tech::TechLevels;

    use super::{data, data_str};

    const A: SideId = SideId(0);
    const B: SideId = SideId(1);

    fn side(id: SideId) -> SideState {
        SideState {
            id,
            tech: TechLevels::default(),
            national_morale_pct: 100,
            mpp: 0,
            base_income: 0,
            purchase_limits: BTreeMap::new(),
            purchase_alt: Default::default(),
            purchased: BTreeMap::new(),
            loss_sensitivity: 1,
            steps_lost: 0,
            income_bonus_pct: 0,
            exp_bonus: 0,
            spotting_bonus: 0,
            readiness_bonus_pct: 0,
            difficulty_scale_easy_pct: 100,
            night_combat: Vec::new(),
        }
    }

    fn unit(class: &str, side: SideId, hex: Hex) -> UnitSetup {
        UnitSetup {
            class: class.into(),
            side,
            hex,
            strength: 10,
            morale_pct: 90,
            exp: 0,
            entrenchment: 0,
            supply: Some(10),
            hq_rating: None,
            formation: None,
            nation: None,
            model: None,
            name: None,
            offmap_base: None,
        }
    }

    /// Plain q 0..=8, r −3..=3; A holds q ≤ 3, B holds q ≥ 4. B's tank
    /// stands on B's objective (5,0) (5 VP), A's infantry two hexes off at
    /// (3,0); A's objective (1,0) is worth 60 VP — B attacks (aggressiveness 1).
    fn board() -> GameState {
        let mut map = HexMap::default();
        let mut control = BTreeMap::new();
        for q in 0..=8 {
            for r in -3..=3 {
                map.insert(Hex::new(q, r), HexCell::new("plain"));
                control.insert(Hex::new(q, r), if q <= 3 { A } else { B });
            }
        }
        let src = |q, r| SupplySource {
            hex: Hex::new(q, r),
            value: 10,
        };
        let objective = |q, vp| Objective {
            hex: Hex::new(q, 0),
            nm_value: 5,
            vp,
            income: 0,
        };
        let sc = ScenarioSetup {
            hex_km: None,
            supply_decay_ap: None,
            scale: Default::default(),
            difficulty_overrides: Default::default(),
            seed: 1,
            start_turn: 1,
            sides: vec![side(A), side(B)],
            map,
            control,
            sources: vec![src(0, 0), src(8, 0)],
            units: vec![
                unit("infantry", A, Hex::new(3, 0)),
                unit("tank", B, Hex::new(5, 0)),
            ],
            cities: vec![],
            scheduled_income: vec![],
            objectives: vec![objective(1, 60), objective(5, 5)],
            key_hexes: vec![],
            last_turn: Some(8),
            victory: vec![],
            events: vec![],
            tech_boosts: vec![],
            neutral: vec![],
            offmap_bases: vec![],
            stockpiles: Default::default(),
            variants: BTreeMap::new(),
            conditions: Default::default(),
            war: Default::default(),
        };
        let mut s = GameState::new(data(), sc).unwrap().0;
        s.apply(Command::EndPhase).unwrap(); // B to move
        s
    }

    /// B's phase with `player`'s weights; where B's tank ends it.
    fn tank_after(player: &str) -> Hex {
        let mut s = board();
        let mut params = AiParams::for_player(data_str("ai.json"), player).unwrap();
        params.default_aggressiveness = 1.0;
        params.aggressiveness_jitter = 0.0;
        // B attacks: its hints give the objective sequence (v2 garrisons
        // are the attacking side's).
        let mut hints = AiHints::default();
        hints.sides.insert(
            B,
            SideHints {
                sequence: vec![Hex::new(1, 0)],
                ..SideHints::default()
            },
        );
        let mut ai = AiV1::new(params, hints, 1);
        for _ in 0..100 {
            let c = ai.next(&s);
            if c == Command::EndPhase {
                break;
            }
            s.apply(c).expect("legal");
        }
        s.unit(UnitId(2)).map(|u| u.hex).expect("tank alive")
    }

    /// R-AI-01 «удержание целей» (`v2.keep_objectives`): v1 leaves its
    /// objective empty to go for the dearer one; the garrison of the
    /// attacking side's v2 stays.
    #[test]
    fn r_ai_01_v2_garrison_keeps_the_objective() {
        assert_ne!(
            tank_after("v1"),
            Hex::new(5, 0),
            "v1 goes for the enemy objective"
        );
        assert_eq!(tank_after("v2"), Hex::new(5, 0), "v2 holds its objective");
    }
}
