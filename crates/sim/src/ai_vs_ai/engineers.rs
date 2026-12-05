//! R-MOVE-02, R-ENG-01, R-AI-01 «переправа v2»: what the engineers do on a
//! map with a canal — bridges by edge, roller bridge deployments, and where
//! the «Укрепить» orders go (the far bank, threatened objectives).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ceasefire_core::data::UnitTag;
use ceasefire_core::scenario::axial_to_offset;

use super::canal_audit::canal_bank;
use super::{Command, Game, GameState, Hex};

/// Per side over one game.
#[derive(Debug, Clone, Default)]
pub(super) struct SideEngineers {
    /// «Навести мост» orders of engineers, by edge (`c,r-c,r`, offset).
    pub(super) bridges: BTreeMap<String, u32>,
    /// Roller bridge deployments: (turn, edge).
    pub(super) rollers: Vec<(u32, String)>,
    /// «Укрепить» orders, those on the far bank (not the side's home bank),
    /// those on an objective hex under threat, those on a bridgehead hex.
    pub(super) fortify: u32,
    pub(super) fortify_far: u32,
    pub(super) fortify_threatened: u32,
    pub(super) fortify_bridgehead: u32,
}

/// The canal banks of a game, fixed at its start.
#[derive(Debug, Clone, Default)]
pub(super) struct Banks {
    /// Per side, its home bank: the canal bank (bridges ignored) holding the
    /// most supply source value the side controls at the start.
    home: BTreeMap<u8, BTreeSet<Hex>>,
    /// The threat radius (AI `move.defend_radius`): an objective is under
    /// threat with an enemy ground unit this close.
    radius: u32,
}

impl Banks {
    /// `None` on a map without a canal.
    pub(super) fn new(s: &GameState, radius: u32) -> Option<Self> {
        s.map().canals().next()?;
        let mut home = BTreeMap::new();
        for side in s.sides().iter().map(|x| x.id) {
            let mut by_bank: Vec<(BTreeSet<Hex>, u32)> = Vec::new();
            for h in s.source_hexes() {
                if s.controller(h) != Some(side) {
                    continue;
                }
                let value = s.source(h).map_or(0, |x| u32::from(x.base));
                if let Some(entry) = by_bank.iter_mut().find(|(b, _)| b.contains(&h)) {
                    entry.1 += value;
                } else if let Ok(bank) = canal_bank(s, h) {
                    by_bank.push((bank, value));
                }
            }
            if let Some((bank, _)) = by_bank
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.first().cmp(&a.0.first())))
            {
                home.insert(side.0, bank);
            }
        }
        Some(Self { home, radius })
    }

    fn far(&self, side: u8, h: Hex) -> bool {
        self.home.get(&side).is_some_and(|b| !b.contains(&h))
    }
}

fn edge_key(a: Hex, b: Hex) -> String {
    let (x, y) = (a.min(b), a.max(b));
    let (x, y) = (axial_to_offset(x), axial_to_offset(y));
    format!("{},{}-{},{}", x[0], x[1], y[0], y[1])
}

fn has_tag(s: &GameState, class: &str, tag: UnitTag) -> bool {
    s.data().units.get(class).is_ok_and(|c| c.has_tag(tag))
}

/// Records an engineer order of the active side on the state before it.
pub(super) fn engineer_order(
    s: &GameState,
    c: &Command,
    banks: Option<&Banks>,
    out: &mut BTreeMap<u8, SideEngineers>,
) {
    let Some(banks) = banks else {
        return;
    };
    let side = s.active_side().0;
    match c {
        Command::BuildBridge { unit, toward } => {
            let Some(u) = s.unit(*unit) else {
                return;
            };
            let key = edge_key(u.hex, *toward);
            let e = out.entry(side).or_default();
            if has_tag(s, &u.class, UnitTag::RollerBridge) {
                e.rollers.push((s.turn(), key));
            } else {
                *e.bridges.entry(key).or_default() += 1;
            }
        }
        Command::Fortify { unit } => {
            let Some(u) = s.unit(*unit) else {
                return;
            };
            let h = u.hex;
            let threatened = s.objectives().iter().any(|o| o.hex == h)
                && s.units().any(|x| {
                    x.side != u.side
                        && s.data()
                            .units
                            .get(&x.class)
                            .is_ok_and(|k| k.target_class.is_ground())
                        && x.hex.distance(h) <= banks.radius
                });
            let far = banks.far(side, h);
            let bridgehead = far
                && h.neighbors()
                    .iter()
                    .any(|n| s.map().has_canal(h, *n) && s.map().has_bridge(h, *n));
            let e = out.entry(side).or_default();
            e.fortify += 1;
            e.fortify_far += u32::from(far);
            e.fortify_threatened += u32::from(threatened);
            e.fortify_bridgehead += u32::from(bridgehead);
        }
        _ => {}
    }
}

/// JSON: per side, bridges by edge, roller deployments, fortify shares.
pub(super) fn engineers_summary(games: &[Game]) -> serde_json::Value {
    let n = games.len().max(1) as f64;
    let get = |g: &Game, side: u8| g.engineers.get(&side).cloned().unwrap_or_default();
    let ratio = |a: u32, b: u32| {
        if b > 0 {
            f64::from(a) / f64::from(b)
        } else {
            0.0
        }
    };
    let sides: BTreeMap<String, serde_json::Value> = (0u8..2)
        .map(|side| {
            let mut edges: BTreeMap<String, u32> = BTreeMap::new();
            let mut roller_edges: BTreeMap<String, u32> = BTreeMap::new();
            let mut roller_turns: BTreeMap<u32, u32> = BTreeMap::new();
            let (mut fortify, mut far, mut threatened, mut head) = (0, 0, 0, 0);
            let mut roller_games = 0u32;
            let mut first_turns: Vec<u32> = Vec::new();
            for g in games {
                let e = get(g, side);
                for (k, v) in &e.bridges {
                    *edges.entry(k.clone()).or_default() += v;
                }
                if let Some((t, _)) = e.rollers.first() {
                    roller_games += 1;
                    first_turns.push(*t);
                    *roller_turns.entry(*t).or_default() += 1;
                }
                for (_, k) in &e.rollers {
                    *roller_edges.entry(k.clone()).or_default() += 1;
                }
                fortify += e.fortify;
                far += e.fortify_far;
                threatened += e.fortify_threatened;
                head += e.fortify_bridgehead;
            }
            let bridges: u32 = edges.values().sum();
            let mean_turn = if first_turns.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::json!(
                    f64::from(first_turns.iter().sum::<u32>()) / first_turns.len() as f64
                )
            };
            (
                side.to_string(),
                serde_json::json!({
                    "bridge_orders": bridges,
                    "bridge_orders_per_game": f64::from(bridges) / n,
                    "bridges_by_edge": edges,
                    "roller": {
                        "games_with_deploy": f64::from(roller_games) / n,
                        "first_deploy_mean_turn": mean_turn,
                        "first_deploy_turn": roller_turns,
                        "by_edge": roller_edges,
                    },
                    "fortify": {
                        "orders": fortify,
                        "per_game": f64::from(fortify) / n,
                        "far_bank": far,
                        "far_bank_share": ratio(far, fortify),
                        "threatened_objective": threatened,
                        "threatened_objective_share": ratio(threatened, fortify),
                        "bridgehead": head,
                        "bridgehead_share": ratio(head, fortify),
                    },
                }),
            )
        })
        .collect();
    serde_json::json!({ "sides": sides })
}

pub(super) fn render_engineers(out: &mut String, games: &[Game], keys: &BTreeMap<u8, String>) {
    if !games.iter().any(|g| g.has_canal) {
        return;
    }
    let v = engineers_summary(games);
    out.push_str("\n## Инженеры и переправа (R-MOVE-02, R-ENG-01)\n\n");
    out.push_str("«Дальний берег» — гекс не на своём берегу (берег главных источников стороны на старте); «цель под угрозой» — гекс цели с наземным юнитом противника в радиусе `move.defend_radius`; «плацдарм» — гекс дальнего берега у построенного моста.\n\n");
    out.push_str("| Сторона | Мостов инженеров на партию | Роликовый мост: партий | Средний ход | Укрепить на партию | Дальний берег | Цель под угрозой | Плацдарм |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for side in 0u8..2 {
        let x = &v["sides"][side.to_string()];
        let f = |p: &serde_json::Value| p.as_f64().unwrap_or(0.0);
        let name = keys.get(&side).cloned().unwrap_or_else(|| side.to_string());
        let turn = x["roller"]["first_deploy_mean_turn"]
            .as_f64()
            .map_or("—".to_owned(), |t| format!("{t:.1}"));
        let _ = writeln!(
            out,
            "| {name} | {:.2} | {:.1}% | {turn} | {:.2} | {:.1}% | {:.1}% | {:.1}% |",
            f(&x["bridge_orders_per_game"]),
            f(&x["roller"]["games_with_deploy"]) * 100.0,
            f(&x["fortify"]["per_game"]),
            f(&x["fortify"]["far_bank_share"]) * 100.0,
            f(&x["fortify"]["threatened_objective_share"]) * 100.0,
            f(&x["fortify"]["bridgehead_share"]) * 100.0,
        );
    }
    for side in 0u8..2 {
        let x = &v["sides"][side.to_string()];
        let edges = x["bridges_by_edge"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let rollers = x["roller"]["by_edge"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        if edges.is_empty() && rollers.is_empty() {
            continue;
        }
        let name = keys.get(&side).cloned().unwrap_or_else(|| side.to_string());
        let list = |m: &serde_json::Map<String, serde_json::Value>| {
            m.iter()
                .map(|(k, c)| format!("{k}: {}", c.as_u64().unwrap_or(0)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let _ = writeln!(
            out,
            "\n{name}: мосты инженеров по рёбрам — {}; роликовый мост — {}.",
            if edges.is_empty() {
                "—".to_owned()
            } else {
                list(&edges)
            },
            if rollers.is_empty() {
                "—".to_owned()
            } else {
                list(&rollers)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_eng_01_engineer_metric_shares() {
        let mut a = Game {
            has_canal: true,
            ..Game::default()
        };
        a.engineers.insert(
            0,
            SideEngineers {
                bridges: BTreeMap::from([("2,6-3,6".to_owned(), 2)]),
                rollers: vec![(8, "3,11-4,11".to_owned())],
                fortify: 4,
                fortify_far: 3,
                fortify_threatened: 1,
                fortify_bridgehead: 2,
            },
        );
        let b = Game {
            has_canal: true,
            ..Game::default()
        };
        let v = engineers_summary(&[a, b]);
        let x = &v["sides"]["0"];
        assert_eq!(x["bridge_orders"], 2);
        assert_eq!(x["roller"]["games_with_deploy"], 0.5);
        assert_eq!(x["roller"]["first_deploy_mean_turn"], 8.0);
        assert_eq!(x["fortify"]["far_bank_share"], 0.75);
        assert_eq!(x["fortify"]["threatened_objective_share"], 0.25);
        assert_eq!(x["fortify"]["bridgehead_share"], 0.5);
        assert_eq!(v["sides"]["1"]["fortify"]["orders"], 0);
    }

    #[test]
    fn r_move_02_edge_key_is_one_for_both_directions() {
        let (a, b) = (Hex::new(2, 5), Hex::new(3, 4));
        assert_eq!(edge_key(a, b), edge_key(b, a));
    }
}
