//! R-NM-02 threshold hint in the desktop app (stage 6 step 4, the editor in
//! Tauri): AI v2 against AI v2 on the saved working scenario, natively —
//! the same games and summary as `sim ai-vs-ai --players v2,v2 --json`
//! (`ceasefire_ai::series`, shared with `sim`). A job runs in background
//! threads (never the UI thread); the client polls its progress and may
//! cancel it between games. Game i uses seed `seed + i`, so the result does
//! not depend on the number of threads.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ceasefire_ai::series::{play_hint_game, GameEnd, HintSetup, HintSummary};
use ceasefire_core::data::{GameData, GameDataJson};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::editor::EditorStore;

/// The most games of one hint (client/sim-hint.ts `MAX_RUNS`).
pub const MAX_RUNS: u32 = 2000;

/// The game tables the client has loaded (data/rules.json, terrain, units, tech, ai.json of this build).
#[derive(Debug, Clone, Deserialize)]
pub struct HintData {
    pub rules: String,
    pub terrain: String,
    pub units: String,
    pub tech: String,
    pub ai: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Running { done: u32, total: u32 },
    Done { result: HintSummary },
    Failed { error: String },
    Cancelled,
}

struct Job {
    total: u32,
    done: AtomicU32,
    cancel: AtomicBool,
    end: Mutex<Option<JobState>>,
}

impl Job {
    fn state(&self) -> JobState {
        match self.end.lock().ok().and_then(|e| e.clone()) {
            Some(s) => s,
            None => JobState::Running {
                done: self.done.load(Ordering::Relaxed),
                total: self.total,
            },
        }
    }
}

#[derive(Default)]
pub struct Hints {
    jobs: Mutex<HashMap<u32, Arc<Job>>>,
    next: AtomicU32,
}

impl Hints {
    /// Starts a series in a background thread; the job id to poll.
    pub fn start(
        &self,
        setup: HintSetup,
        runs: u32,
        seed: u64,
        threads: usize,
    ) -> Result<u32, String> {
        if runs == 0 || runs > MAX_RUNS {
            return Err(format!("runs must be 1..{MAX_RUNS}"));
        }
        let job = Arc::new(Job {
            total: runs,
            done: AtomicU32::new(0),
            cancel: AtomicBool::new(false),
            end: Mutex::new(None),
        });
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.jobs
            .lock()
            .map_err(|e| e.to_string())?
            .insert(id, Arc::clone(&job));
        std::thread::Builder::new()
            .name(format!("hint-{id}"))
            .spawn(move || {
                let end = match run_series(&setup, runs, seed, threads, &job.done, &job.cancel) {
                    Ok(Some(result)) => JobState::Done { result },
                    Ok(None) => JobState::Cancelled,
                    Err(error) => JobState::Failed { error },
                };
                if let Ok(mut e) = job.end.lock() {
                    *e = Some(end);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// The job's state; a finished one is forgotten once read.
    pub fn poll(&self, id: u32) -> Option<JobState> {
        let mut jobs = self.jobs.lock().ok()?;
        let state = jobs.get(&id)?.state();
        if !matches!(state, JobState::Running { .. }) {
            jobs.remove(&id);
        }
        Some(state)
    }

    pub fn cancel(&self, id: u32) {
        if let Some(job) = self.jobs.lock().ok().and_then(|j| j.get(&id).cloned()) {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// The game data from the client's tables, the scenario's texts and `ai.json`.
pub fn hint_setup(
    data: &HintData,
    scenario: (String, String, Option<String>),
) -> Result<HintSetup, String> {
    let game = GameData::from_json(GameDataJson {
        rules: &data.rules,
        terrain: &data.terrain,
        units: &data.units,
        tech: &data.tech,
    })
    .map_err(|e| e.to_string())?;
    HintSetup::new(Arc::new(game), &data.ai, scenario.0, scenario.1, scenario.2)
}

/// Games `seed .. seed + runs` on up to `threads` threads; `done` counts
/// finished games; `cancel` stops before the next game (None — cancelled).
pub fn run_series(
    setup: &HintSetup,
    runs: u32,
    seed: u64,
    threads: usize,
    done: &AtomicU32,
    cancel: &AtomicBool,
) -> Result<Option<HintSummary>, String> {
    let next = AtomicU32::new(0);
    let slots: Mutex<Vec<Option<Result<GameEnd, String>>>> = Mutex::new(vec![None; runs as usize]);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, runs.max(1) as usize) {
            scope.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= runs {
                    return;
                }
                let r = play_hint_game(setup, seed + u64::from(i));
                let failed = r.is_err();
                if let Ok(mut s) = slots.lock() {
                    s[i as usize] = Some(r);
                }
                done.fetch_add(1, Ordering::Relaxed);
                if failed {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
        }
    });
    let mut games = Vec::with_capacity(runs as usize);
    for slot in slots.into_inner().map_err(|e| e.to_string())? {
        match slot {
            Some(Ok(g)) => games.push(g),
            Some(Err(e)) => return Err(e),
            None => return Ok(None),
        }
    }
    Ok(Some(HintSummary::of(&games)))
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// Starts a hint on the saved working scenario `id`.
#[tauri::command]
pub fn editor_hint_start(
    store: State<'_, EditorStore>,
    hints: State<'_, Hints>,
    id: String,
    runs: u32,
    seed: u64,
    data: HintData,
) -> Result<u32, String> {
    let setup = hint_setup(&data, store.scenario_texts(&id)?)?;
    hints.start(setup, runs, seed, threads())
}

#[tauri::command]
pub fn editor_hint_poll(hints: State<'_, Hints>, job: u32) -> Result<JobState, String> {
    hints.poll(job).ok_or_else(|| "no such job".to_owned())
}

#[tauri::command]
pub fn editor_hint_cancel(hints: State<'_, Hints>, job: u32) {
    hints.cancel(job);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The repository's data folder, found at run time (never at compile time).
    fn data_dir() -> PathBuf {
        let start = std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().expect("cwd"));
        start
            .ancestors()
            .map(|p| p.join("data"))
            .find(|d| d.join("rules.json").is_file())
            .expect("data/rules.json above the crate")
    }

    fn setup(scenario: &str) -> HintSetup {
        let d = data_dir();
        let read = |p: PathBuf| {
            std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        };
        let data = HintData {
            rules: read(d.join("rules.json")),
            terrain: read(d.join("terrain.json")),
            units: read(d.join("units.json")),
            tech: read(d.join("tech.json")),
            ai: read(d.join("ai.json")),
        };
        let dir = d.join("scenarios").join(scenario);
        hint_setup(
            &data,
            (
                read(dir.join("scenario.json")),
                read(dir.join("map.json")),
                std::fs::read_to_string(dir.join("events.json")).ok(),
            ),
        )
        .expect("setup")
    }

    #[test]
    fn r_nm_02_series_does_not_depend_on_threads() {
        let s = setup("golan67");
        let (done, cancel) = (AtomicU32::new(0), AtomicBool::new(false));
        let one = run_series(&s, 3, 1, 1, &done, &cancel).unwrap().unwrap();
        assert_eq!(done.load(Ordering::Relaxed), 3);
        let many = run_series(&s, 3, 1, 3, &AtomicU32::new(0), &cancel)
            .unwrap()
            .unwrap();
        assert_eq!(one, many);
        assert_eq!(one.runs, 3);
        assert_eq!(one.wins.len(), 2);
    }

    #[test]
    fn r_nm_02_cancel_stops_the_series() {
        let s = setup("golan67");
        let cancel = AtomicBool::new(true);
        assert_eq!(
            run_series(&s, 5, 1, 2, &AtomicU32::new(0), &cancel).unwrap(),
            None
        );
    }

    #[test]
    fn jobs_report_progress_and_forget_finished_ones() {
        let hints = Hints::default();
        assert!(hints.start(setup("golan67"), 0, 1, 1).is_err());
        assert!(hints.start(setup("golan67"), MAX_RUNS + 1, 1, 1).is_err());
        let id = hints.start(setup("golan67"), 1, 7, 1).unwrap();
        let state = loop {
            match hints.poll(id).expect("job") {
                JobState::Running { total, .. } => {
                    assert_eq!(total, 1);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                other => break other,
            }
        };
        assert!(
            matches!(state, JobState::Done { ref result } if result.runs == 1),
            "{state:?}"
        );
        assert!(hints.poll(id).is_none());
        // A bad scenario is an error before any job starts.
        let d = data_dir();
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        let data = HintData {
            rules: read(d.join("rules.json")),
            terrain: read(d.join("terrain.json")),
            units: read(d.join("units.json")),
            tech: read(d.join("tech.json")),
            ai: read(d.join("ai.json")),
        };
        assert!(hint_setup(&data, ("{}".into(), "{}".into(), None)).is_err());
    }

    #[test]
    fn job_state_json_is_what_the_client_reads() {
        let v = serde_json::to_value(JobState::Running { done: 2, total: 5 }).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"state": "running", "done": 2, "total": 5})
        );
        let v = serde_json::to_value(JobState::Cancelled).unwrap();
        assert_eq!(v, serde_json::json!({"state": "cancelled"}));
    }
}
