//! R-NM-02 threshold hint (stage 6 step 4, the editor): games of AI v2
//! against AI v2 on one scenario and the summary the editor reads — the same
//! game as `sim ai-vs-ai --players v2,v2` (no fog, no difficulty, binomial
//! losses) without its diagnostics, and the same fields of its `--json`
//! (`sim` builds them with [`HintSummary::of`]). Pure: no threads, no I/O;
//! the caller runs the seeds where it likes (`sim` and the desktop app in
//! parallel threads). Game i of a series always uses seed `seed + i`.

use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::game::{GameState, NewGameOptions, Outcome};
use ceasefire_core::scenario::load_scenario;
use ceasefire_core::side::SideId;
use serde::Serialize;

use crate::{play_phase_with_refusals, AiHints, AiParams, AiV1};

/// Guard: phases per game (as `sim ai-vs-ai`).
pub const MAX_PHASES: u32 = 200;
/// R-NM-02 (decision 2026-12-01): thresholds are fitted on v2 against v2.
pub const HINT_PLAYER: &str = "v2";

/// What every game of a hint series shares.
pub struct HintSetup {
    data: Arc<GameData>,
    scenario: String,
    map: String,
    events: Option<String>,
    /// `ai.json` as is: AI v1's base weights (`sim` builds `AiV1` the same way).
    base: AiParams,
    /// AI v2's weights, for every side.
    v2: AiParams,
    hints: AiHints,
}

impl HintSetup {
    /// The data, `ai.json` and the scenario's texts; checks that the scenario loads.
    pub fn new(
        data: Arc<GameData>,
        ai_json: &str,
        scenario: String,
        map: String,
        events: Option<String>,
    ) -> Result<Self, String> {
        load_scenario(&scenario, &map, events.as_deref()).map_err(|e| e.to_string())?;
        Ok(Self {
            base: AiParams::from_json(ai_json)?,
            v2: AiParams::for_player(ai_json, HINT_PLAYER)?,
            hints: AiHints::from_scenario_json(&scenario)?,
            data,
            scenario,
            map,
            events,
        })
    }
}

/// How one game ended (what the hint needs of it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEnd {
    /// `None` — a draw.
    pub winner: Option<SideId>,
    /// Ended by national morale (R-NM-02 sudden death), not by the date.
    pub sudden_death: bool,
    /// Victory points per side.
    pub vp: Vec<(SideId, i32)>,
}

impl GameEnd {
    pub fn of(o: &Outcome) -> Self {
        Self {
            winner: o.winner,
            sudden_death: o.reason == ceasefire_core::game::EndReason::SuddenDeath,
            vp: o.vp.clone(),
        }
    }
}

/// One game of AI v2 against AI v2 with `seed`, as `sim ai-vs-ai --players v2,v2` plays it.
pub fn play_hint_game(setup: &HintSetup, seed: u64) -> Result<GameEnd, String> {
    let mut scn = load_scenario(&setup.scenario, &setup.map, setup.events.as_deref())
        .map_err(|e| e.to_string())?;
    scn.seed = seed;
    NewGameOptions::default()
        .apply(&mut scn)
        .map_err(|e| e.to_string())?;
    let sides: Vec<SideId> = scn.sides.iter().map(|s| s.id).collect();
    let (mut s, _) = GameState::new(Arc::clone(&setup.data), scn).map_err(|e| e.to_string())?;
    s.set_variance(ceasefire_core::combat::Variance::Binomial);
    let mut ai = sides.into_iter().fold(
        AiV1::new(setup.base.clone(), setup.hints.clone(), seed),
        |ai, side| ai.with_side_params(side, setup.v2.clone()),
    );
    let mut phases = 0;
    while s.outcome().is_none() && phases < MAX_PHASES {
        let max = ai.max_commands_for(s.active_side());
        let retry = s.variants().fog;
        play_phase_with_refusals(
            &mut s,
            |st, rejected| {
                if let Some(command) = rejected {
                    ai.on_refused(st, command);
                }
                ai.next(st)
            },
            max,
            retry,
        )
        .map_err(|e| e.to_string())?;
        phases += 1;
    }
    s.outcome()
        .map(GameEnd::of)
        .ok_or_else(|| "the game did not end".to_owned())
}

/// The part of `sim ai-vs-ai --json` the editor's threshold hint reads
/// (client/src/editor/thresholds.ts `SimRun`), field names as there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HintSummary {
    pub runs: usize,
    /// Share of games won, per side (sides in the order of the first game's VP).
    pub wins: Vec<f64>,
    pub draws: f64,
    /// VP of side 0 minus side 1 in the games ended by the date, sorted.
    pub vp_margins_by_date: Vec<i32>,
    pub sudden_death_share: f64,
    /// Share of games won by national morale, per side.
    pub sudden_death_wins: Vec<f64>,
}

impl HintSummary {
    pub fn of(games: &[GameEnd]) -> Self {
        let n = games.len().max(1) as f64;
        let sides: Vec<SideId> = games
            .first()
            .map(|g| g.vp.iter().map(|(s, _)| *s).collect())
            .unwrap_or_default();
        let share = |f: &dyn Fn(&GameEnd) -> bool| games.iter().filter(|g| f(g)).count() as f64 / n;
        let mut vp_margins_by_date: Vec<i32> = games
            .iter()
            .filter(|g| !g.sudden_death)
            .map(|g| {
                let v = |s: u8| g.vp.iter().find(|x| x.0 .0 == s).map_or(0, |x| x.1);
                v(0) - v(1)
            })
            .collect();
        vp_margins_by_date.sort_unstable();
        Self {
            runs: games.len(),
            wins: sides
                .iter()
                .map(|s| share(&|g| g.winner == Some(*s)))
                .collect(),
            draws: share(&|g| g.winner.is_none()),
            vp_margins_by_date,
            sudden_death_share: share(&|g| g.sudden_death),
            sudden_death_wins: sides
                .iter()
                .map(|s| share(&|g| g.sudden_death && g.winner == Some(*s)))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(winner: Option<u8>, sudden_death: bool, vp: [i32; 2]) -> GameEnd {
        GameEnd {
            winner: winner.map(SideId),
            sudden_death,
            vp: vec![(SideId(0), vp[0]), (SideId(1), vp[1])],
        }
    }

    #[test]
    fn r_nm_02_hint_summary_fields() {
        let s = HintSummary::of(&[
            end(Some(0), false, [30, 10]),
            end(None, false, [5, 5]),
            end(Some(1), true, [0, 40]),
            end(Some(1), false, [-5, 20]),
        ]);
        assert_eq!(s.runs, 4);
        assert_eq!(s.wins, vec![0.25, 0.5]);
        assert_eq!(s.draws, 0.25);
        assert_eq!(s.vp_margins_by_date, vec![-25, 0, 20]);
        assert_eq!(s.sudden_death_share, 0.25);
        assert_eq!(s.sudden_death_wins, vec![0.0, 0.25]);
        let json = serde_json::to_value(&s).unwrap();
        for k in [
            "runs",
            "wins",
            "draws",
            "vp_margins_by_date",
            "sudden_death_share",
            "sudden_death_wins",
        ] {
            assert!(json.get(k).is_some(), "{k}");
        }
    }

    #[test]
    fn empty_series_is_all_zero() {
        let s = HintSummary::of(&[]);
        assert_eq!(s.runs, 0);
        assert!(s.wins.is_empty() && s.vp_margins_by_date.is_empty());
        assert_eq!(s.draws, 0.0);
    }
}
