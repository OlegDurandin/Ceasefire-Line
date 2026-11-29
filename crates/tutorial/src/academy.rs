//! R-TUT-06: the «Академия командования» catalog (`data/academy.json`) —
//! modules, lessons in their teaching order, the mechanics each one teaches
//! and why a lesson is not playable yet. A playable lesson is an ordinary
//! lesson folder (`data/scenarios/<id>/`: scenario, map, `tutorial.json`
//! with `block: academy`, `solution.json`), played by the same tracker.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::lesson::{Block, HintMode, Lesson};

/// R-TUT-06: is the lesson playable in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatus {
    Available,
    /// «Недоступен в текущей версии»: `blocked_by` says what it waits for.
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Module {
    /// Locale `academy.module.<id>`.
    pub id: String,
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
    /// R-TUT-08: the default hint mode.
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// The per-lesson locale keys every card has.
pub const LESSON_KEYS: [&str; 9] = [
    "name",
    "conflict",
    "period",
    "region",
    "context",
    "goal",
    "victory",
    "adaptation",
    "history",
];

/// R-TUT-06: the four modules of the academy, in order.
pub const MODULES: [&str; 4] = ["basics", "tactics", "operations", "command"];

impl Academy {
    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("academy.json: {e}"))
    }

    pub fn lesson(&self, id: &str) -> Option<&AcademyLesson> {
        self.lessons.iter().find(|l| l.id == id)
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
        for (k, m) in self.modules.iter().enumerate() {
            for id in &m.lessons {
                if module_of.insert(id.as_str(), k).is_some() {
                    return Err(format!("lesson {id}: in two modules"));
                }
            }
        }
        let mut last_module = 0;
        let mut last_hints = HintMode::Guided;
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
            if l.hints < last_hints {
                return Err(at(format!(
                    "hints {:?} after {:?}: the academy only loosens",
                    l.hints, last_hints
                )));
            }
            last_hints = l.hints;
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
                if let Some(m) = l.mechanics.iter().find(|m| !taught.contains(m.as_str())) {
                    return Err(at(format!("the final lesson teaches a new mechanic {m}")));
                }
            }
            taught.extend(l.mechanics.iter().map(String::as_str));
        }
        if let Some(id) = module_of.keys().find(|id| !seen.contains(*id)) {
            return Err(format!("module lists unknown lesson {id}"));
        }
        Ok(())
    }

    /// A playable lesson's `tutorial.json` matches its card.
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
            out.push(format!("side.{}", l.side));
        }
        out
    }
}
