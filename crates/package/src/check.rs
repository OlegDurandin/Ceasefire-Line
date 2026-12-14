//! The scenario of a package, checked before it is installed (designer
//! 2026-12-05: «загрузка карты до установки») — the per-scenario part of
//! `sim check-data` ([`review_scenario`], stage 6 step 7): it loads, its
//! texts are complete, the core's scenario issues are errors, a game starts
//! from it, the baked tiles paint this map.

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_core::data::GameData;

use crate::review::{review_scenario, Area, ReviewContext};
use crate::texts::Locales;
use crate::PackageError;

/// A scenario that passed: its unit count and the warnings to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioCheck {
    pub units: usize,
    pub warnings: Vec<String>,
}

/// Checks the scenario of a package's files against the local tables.
/// `locales` — the common `data/locale/<lang>.json` by language: the
/// scenario's texts must complete them (an error, designer 2026-12-07).
/// The repository's own content rules (real names) and the bake profiles'
/// road exceptions are not a package's: `sim check-data` adds them.
pub fn check_scenario(
    data: &Arc<GameData>,
    files: &BTreeMap<String, Vec<u8>>,
    locales: &Locales,
) -> Result<ScenarioCheck, PackageError> {
    let review = review_scenario(data, files, locales, &ReviewContext::default());
    if let Some(first) = review.errors().next() {
        return Err(match (first.area, &first.issue) {
            (_, Some(_)) => {
                let issues: Vec<&str> = review
                    .errors()
                    .filter(|f| f.issue.is_some())
                    .map(|f| f.message.as_str())
                    .collect();
                PackageError::Scenario(format!("scenario issues: {}", issues.join(", ")))
            }
            (Area::Texts, None) => PackageError::Texts(
                first
                    .message
                    .strip_prefix("texts: ")
                    .unwrap_or(&first.message)
                    .to_owned(),
            ),
            _ => PackageError::Scenario(first.message.clone()),
        });
    }
    Ok(ScenarioCheck {
        units: review.units.unwrap_or(0),
        warnings: review.warnings().map(|f| f.message.clone()).collect(),
    })
}
