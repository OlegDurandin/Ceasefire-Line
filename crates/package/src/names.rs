//! AGENTS.md «Содержание и тон» (designer 2026-11-29): real names of
//! commanders, ministers and heads of state appear only in briefings. The
//! names, the checked key prefixes, the phrases that are not names and the
//! official unit names where a person's name is allowed live in
//! `data/names_check.json`. One check for `sim check-data` and the editor
//! (WASM, stage 6 step 6: before saving the scenario's texts).

use serde_json::Value;

/// A real name found in a text: the key and the name as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameHit {
    pub key: String,
    pub name: String,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Every name of `cfg.names[lang]` found in the values of keys with a
/// checked prefix (`locale` — a JSON object of texts): a name counts where
/// no letter precedes it (endings may follow: «Хусейна») and it is not
/// inside an `allow` phrase. Official unit names (`unit_names`) included.
pub fn name_hits(cfg: &Value, lang: &str, locale: &Value) -> Vec<NameHit> {
    let prefixes = strings(cfg.get("prefixes"));
    let names = strings(cfg.pointer(&format!("/names/{lang}")));
    let allow = strings(cfg.get("allow"));
    let mut out = Vec::new();
    let Some(map) = locale.as_object() else {
        return out;
    };
    for (key, value) in map {
        if !prefixes.iter().any(|p| key.starts_with(p.as_str())) {
            continue;
        }
        let Some(text) = value.as_str() else { continue };
        let allowed: Vec<(usize, usize)> = allow
            .iter()
            .flat_map(|a| {
                text.match_indices(a.as_str())
                    .map(|(i, m)| (i, i + m.len()))
            })
            .collect();
        for name in &names {
            let found = text.match_indices(name.as_str()).any(|(i, m)| {
                let free = !text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphabetic);
                let end = i + m.len();
                free && !allowed.iter().any(|&(a, b)| a <= i && end <= b)
            });
            if found {
                out.push(NameHit {
                    key: key.clone(),
                    name: name.clone(),
                });
            }
        }
    }
    out
}

/// The hits the rule forbids: [`name_hits`] without the keys of
/// `unit_names` (official unit names, designer 2026-11-29).
pub fn forbidden_names(cfg: &Value, lang: &str, locale: &Value) -> Vec<NameHit> {
    name_hits(cfg, lang, locale)
        .into_iter()
        .filter(|h| {
            cfg.pointer("/unit_names")
                .and_then(|p| p.get(&h.key))
                .is_none()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hit(key: &str, name: &str) -> NameHit {
        NameHit {
            key: key.to_owned(),
            name: name.to_owned(),
        }
    }

    /// A real name in an event is found (with an ending); a region in
    /// `allow`, a name inside a longer word and briefings are not.
    #[test]
    fn names_rule_finds_real_names_outside_briefings() {
        let cfg = json!({
            "prefixes": ["event.", "formation."],
            "names": {"ru": ["Хусейн", "Шарон", "Хаким Амер"]},
            "allow": ["ха-Шарон"]
        });
        let ru = json!({
            "event.a": "просил короля Хусейна остаться",
            "formation.b": "бригада «ха-Шарон»",
            "event.c": "Американский танк, юсейн",
            "briefing.d": "король Хусейн",
            "event.e": "Иордания соглашается"
        });
        assert_eq!(name_hits(&cfg, "ru", &ru), vec![hit("event.a", "Хусейн")]);
    }

    /// Official unit names stay allowed; other languages use their own list.
    #[test]
    fn unit_names_are_allowed_and_languages_apart() {
        let cfg = json!({
            "prefixes": ["formation.", "event."],
            "names": {"ru": ["Талал"], "en": ["Talal"]},
            "unit_names": {"formation.jor_talal": "official"}
        });
        let en = json!({
            "formation.jor_talal": "King Talal Brigade",
            "event.x": "King Talal speaks",
            "event.y": "Талал"
        });
        assert_eq!(name_hits(&cfg, "en", &en).len(), 2);
        assert_eq!(
            forbidden_names(&cfg, "en", &en),
            vec![hit("event.x", "Talal")]
        );
        assert!(forbidden_names(&cfg, "de", &en).is_empty());
    }
}
