//! R-ACAD-01: the «Академия командования» catalog (`data/academy.json`) —
//! modules (with their hint mode, opponent and balance target, R-ACAD-02,
//! R-TUT-05), lessons in their teaching order, the mechanics each one
//! teaches, sources and simplifications (R-ACAD-06) and why a lesson is not
//! playable yet (R-ACAD-07). A playable lesson is an ordinary lesson folder
//! (`data/scenarios/<id>/`: scenario, map, `tutorial.json` with
//! `block: academy`, `solution.json`), played by the same tracker.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::lesson::{Block, HintMode, Lesson, Opponent};

/// R-ACAD-07: is the lesson playable in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatus {
    Available,
    /// «Недоступен в этой версии»: `blocked_by` says what it waits for.
    Unavailable,
}

/// What an unavailable lesson waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DependencyKind {
    /// Scenario, map, texts of the lesson itself.
    Content,
    /// A rule the core does not have yet.
    Mechanic,
    /// Pictures: miniatures, briefing illustration.
    Assets,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub id: String,
    pub kind: DependencyKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    /// Locale `academy.module.<id>`.
    pub id: String,
    /// R-ACAD-02: the hint mode of the module's lessons (guided — module I,
    /// assisted — II–III, independent — IV).
    pub hints: HintMode,
    /// R-ACAD-02: who plays the other side (module I passive, then AI v1).
    pub opponent: Opponent,
    /// R-ACAD-02: the player can lose (from module II on).
    pub defeat: bool,
    /// R-TUT-05: the balance target of a lesson against the AI — the share
    /// of AI v1 (player's side) wins against AI v1, `[min, max]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub win_rate: Option<[f64; 2]>,
    pub lessons: Vec<String>,
}

/// One lesson card. Texts are locale keys `academy.<id>.*` (see
/// [`Academy::text_keys`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcademyLesson {
    /// Also the scenario folder of a playable lesson.
    pub id: String,
    /// 1…12: the teaching order (cards, «следующий урок»).
    pub number: u32,
    /// Year of the historical episode.
    pub year: u32,
    /// Side key of the player (scenario.json `sides[].key`), locale `side.<key>`.
    pub side: String,
    pub turns: u32,
    /// Expected minutes to play.
    pub minutes: u32,
    /// Mechanic ids taught (the catalog's `mechanics`).
    pub mechanics: Vec<String>,
    /// R-ACAD-02: the default hint mode (its module's).
    pub hints: HintMode,
    pub status: LessonStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    /// ROADMAP phase (`P0`…`P4`).
    pub phase: String,
    /// assets/manifest.json id of the card picture (none: the map preview).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The map preview of a playable lesson: a file in its folder (e.g. the
    /// smallest baked tile), used when there is no `image`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// R-ACAD-03: an episode smaller than the game's scale, played as an
    /// explicit training adaptation: the briefing shows the line
    /// `academy.<id>.adaptation`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adaptation: bool,
    /// R-ACAD-06: sources of the lesson's facts; the briefing shows them as
    /// descriptions in the player's language (`academy.<id>.source.<n>`).
    pub sources: Vec<String>,
    /// R-ACAD-06: what the lesson simplifies (for review, not shown to the player).
    pub simplifications: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Academy {
    #[serde(default, rename = "_comment", skip_serializing)]
    pub comment: Option<String>,
    /// Mechanic ids, locale `academy.mech.<id>`.
    pub mechanics: Vec<String>,
    /// Dependency ids, locale `academy.dep.<id>`.
    pub dependencies: Vec<Dependency>,
    pub modules: Vec<Module>,
    pub lessons: Vec<AcademyLesson>,
}

/// The per-lesson locale keys every card has (a training adaptation also
/// has `adaptation`, R-ACAD-03).
pub const LESSON_KEYS: [&str; 8] = [
    "name", "conflict", "period", "region", "context", "goal", "victory", "history",
];

/// R-ACAD-06: the locale id of a lesson's source — `S<n>` when the data line
/// starts with «S<n>:», else its 1-based position (as the client reads it,
/// `client/src/tactical/sources.ts`).
pub fn source_id(line: &str, index: usize) -> String {
    let t = line.trim_start();
    if let Some(rest) = t.strip_prefix('S') {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && rest[digits.len()..].trim_start().starts_with(':') {
            return format!("S{digits}");
        }
    }
    (index + 1).to_string()
}

/// R-ACAD-01: the four modules of the academy, in order.
pub const MODULES: [&str; 4] = ["basics", "tactics", "operations", "command"];

impl Academy {
    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("academy.json: {e}"))
    }

    pub fn lesson(&self, id: &str) -> Option<&AcademyLesson> {
        self.lessons.iter().find(|l| l.id == id)
    }

    /// The module a lesson is in.
    pub fn module_of(&self, id: &str) -> Option<&Module> {
        self.modules
            .iter()
            .find(|m| m.lessons.iter().any(|l| l == id))
    }

    /// Ids of the playable lessons, in order.
    pub fn available(&self) -> impl Iterator<Item = &AcademyLesson> {
        self.lessons
            .iter()
            .filter(|l| l.status == LessonStatus::Available)
    }

    /// The catalog is consistent: lessons numbered 1…n in order, each in
    /// exactly one of the four modules (modules in order), mechanics and
    /// dependencies known, a playable lesson has its folder and waits for
    /// nothing, an unavailable one says why, hint modes only loosen along
    /// the academy, the last lesson (the exam) teaches nothing new.
    /// `has_folder(id)`: `data/scenarios/<id>/tutorial.json` exists.
    pub fn check(&self, has_folder: impl Fn(&str) -> bool) -> Result<(), String> {
        let ids: Vec<&str> = self.modules.iter().map(|m| m.id.as_str()).collect();
        if ids != MODULES {
            return Err(format!(
                "academy.json: modules {ids:?}, expected {MODULES:?}"
            ));
        }
        let mechanics: BTreeSet<&str> = self.mechanics.iter().map(String::as_str).collect();
        let deps: BTreeSet<&str> = self.dependencies.iter().map(|d| d.id.as_str()).collect();
        let mut seen = BTreeSet::new();
        let mut module_of: BTreeMap<&str, usize> = BTreeMap::new();
        let mut last_hints = HintMode::Guided;
        for m in &self.modules {
            let at = |e: String| format!("module {}: {e}", m.id);
            if m.hints < last_hints {
                return Err(at(format!(
                    "hints {:?} after {:?}: the academy only loosens",
                    m.hints, last_hints
                )));
            }
            last_hints = m.hints;
            if m.opponent == Opponent::Passive && m.defeat {
                return Err(at("a passive opponent cannot defeat the player".into()));
            }
            match m.win_rate {
                Some(_) if m.opponent != Opponent::Ai => {
                    return Err(at("win_rate without an AI opponent".into()))
                }
                None if m.opponent == Opponent::Ai => {
                    return Err(at("an AI opponent needs its win_rate (R-TUT-05)".into()))
                }
                Some([lo, hi]) if !(0.0 < lo && lo <= hi && hi < 1.0) => {
                    return Err(at(format!("win_rate [{lo}, {hi}]")))
                }
                _ => {}
            }
        }
        for (k, m) in self.modules.iter().enumerate() {
            for id in &m.lessons {
                if module_of.insert(id.as_str(), k).is_some() {
                    return Err(format!("lesson {id}: in two modules"));
                }
            }
        }
        let mut last_module = 0;
        let mut taught: BTreeSet<&str> = BTreeSet::new();
        for (k, l) in self.lessons.iter().enumerate() {
            let at = |e: String| format!("lesson {}: {e}", l.id);
            if !seen.insert(l.id.as_str()) {
                return Err(at("duplicate id".into()));
            }
            if l.number != k as u32 + 1 {
                return Err(at(format!("number {}, expected {}", l.number, k + 1)));
            }
            let module = *module_of
                .get(l.id.as_str())
                .ok_or_else(|| at("in no module".into()))?;
            if module < last_module {
                return Err(at("modules out of the lessons' order".into()));
            }
            last_module = module;
            let hints = self.modules[module].hints;
            if l.hints != hints {
                return Err(at(format!("hints {:?}, its module's {hints:?}", l.hints)));
            }
            if l.sources.is_empty() || l.simplifications.is_empty() {
                return Err(at("sources and simplifications (R-ACAD-06)".into()));
            }
            if l.mechanics.is_empty() {
                return Err(at("no mechanics".into()));
            }
            for m in &l.mechanics {
                if !mechanics.contains(m.as_str()) {
                    return Err(at(format!("unknown mechanic {m}")));
                }
            }
            for d in &l.blocked_by {
                if !deps.contains(d.as_str()) {
                    return Err(at(format!("unknown dependency {d}")));
                }
            }
            if !matches!(l.phase.as_str(), "P0" | "P1" | "P2" | "P3" | "P4") {
                return Err(at(format!("phase {}", l.phase)));
            }
            match l.status {
                LessonStatus::Available if !l.blocked_by.is_empty() => {
                    return Err(at("available but blocked".into()))
                }
                LessonStatus::Available if !has_folder(&l.id) => {
                    return Err(at("available but no lesson folder".into()))
                }
                LessonStatus::Unavailable if l.blocked_by.is_empty() => {
                    return Err(at("unavailable: say why (blocked_by)".into()))
                }
                _ => {}
            }
            let last = k + 1 == self.lessons.len();
            if last {
                // R-ACAD-01/R-TUT-05: the P2 final must rely on lessons 01..09,
                // not on the later, possibly unavailable lessons 10 and 11.
                let earlier: BTreeSet<&str> = self
                    .lessons
                    .iter()
                    .filter(|x| x.number <= 9)
                    .flat_map(|x| x.mechanics.iter().map(String::as_str))
                    .collect();
                if let Some(m) = l.mechanics.iter().find(|m| !earlier.contains(m.as_str())) {
                    return Err(at(format!("the final lesson teaches a new mechanic {m}")));
                }
            }
            taught.extend(l.mechanics.iter().map(String::as_str));
        }
        if let Some(id) = module_of.keys().find(|id| !seen.contains(*id)) {
            return Err(format!("module lists unknown lesson {id}"));
        }
        if let Some(m) = mechanics.iter().find(|m| !taught.contains(*m)) {
            return Err(format!("mechanic {m} is taught by no lesson"));
        }
        Ok(())
    }

    /// A playable lesson's `tutorial.json` matches its card and its module's
    /// opponent (R-ACAD-02).
    pub fn check_lesson(&self, card: &AcademyLesson, lesson: &Lesson) -> Result<(), String> {
        let at = |e: String| format!("lesson {}: tutorial.json {e}", card.id);
        if lesson.block != Block::Academy {
            return Err(at("block is not academy".into()));
        }
        if lesson.order != card.number {
            return Err(at(format!("order {}, card {}", lesson.order, card.number)));
        }
        if lesson.hints != card.hints {
            return Err(at(format!(
                "hints {:?}, card {:?}",
                lesson.hints, card.hints
            )));
        }
        if lesson.objectives.is_empty() {
            return Err(at("no objectives".into()));
        }
        let module = self
            .module_of(&card.id)
            .ok_or_else(|| at("in no module".into()))?;
        if lesson.opponent != module.opponent {
            return Err(at(format!(
                "opponent {:?}, module {} {:?}",
                lesson.opponent, module.id, module.opponent
            )));
        }
        Ok(())
    }

    /// Every locale key of the catalog.
    pub fn text_keys(&self) -> Vec<String> {
        let mut out = vec!["academy.title".to_owned()];
        out.extend(
            self.modules
                .iter()
                .map(|m| format!("academy.module.{}", m.id)),
        );
        out.extend(self.mechanics.iter().map(|m| format!("academy.mech.{m}")));
        out.extend(
            self.dependencies
                .iter()
                .map(|d| format!("academy.dep.{}", d.id)),
        );
        for l in &self.lessons {
            out.extend(LESSON_KEYS.iter().map(|k| format!("academy.{}.{k}", l.id)));
            if l.adaptation {
                out.push(format!("academy.{}.adaptation", l.id));
            }
            out.extend(
                l.sources
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("academy.{}.source.{}", l.id, source_id(s, i))),
            );
            out.push(format!("side.{}", l.side));
        }
        out
    }
}
