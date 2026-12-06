//! R-TAC-03 → a tactical battle: the strategic snapshot (plus the support
//! the core's snapshot does not carry yet) becomes a 10 × 14 battle.
//! T-SCALE-01/02, T-UNIT-01/02, T-SUP-01/02.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::hex::Hex;
use ceasefire_core::rng::Pcg32;
use ceasefire_core::tactical::{Origin, Role, TacticalScenario, TacticalSupport, TacticalUnit};
use ceasefire_core::tech::{TechBranch, TechLevels};
use serde::{Deserialize, Serialize};

use crate::battle::{Battle, Support, TacUnit, TurnMode};
use crate::map::{Cell, TacMap};
use crate::rules::TacRules;
use crate::TacError;

/// The input of a tactical battle: the core's snapshot (R-TAC-03), which
/// also carries the support of each side (T-SUP-01/02).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BattleInput {
    pub scenario: TacticalScenario,
    /// Dumps of T1 before 2026-11-27 carried the support beside the snapshot;
    /// read for a side whose snapshot support is empty (never written anew).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<LegacySupport>,
}

impl BattleInput {
    pub fn new(scenario: TacticalScenario) -> Self {
        Self {
            scenario,
            support: None,
        }
    }

    /// T-SUP-01/02: the support of `role` — from the snapshot (R-TAC-03),
    /// else from an old dump's `support` block.
    pub fn side_support(&self, role: Role) -> TacticalSupport {
        let own = self
            .scenario
            .sides
            .iter()
            .find(|x| x.role == role)
            .map(|x| x.support.clone())
            .unwrap_or_default();
        match (&self.support, own.is_empty()) {
            (Some(l), true) => match role {
                Role::Attacker => l.attacker.to_support(),
                Role::Defender => l.defender.to_support(),
            },
            _ => own,
        }
    }
}

/// One side's support in an old T1 dump (`sim --dump-battles` before the
/// snapshot carried it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LegacySideSupport {
    #[serde(default)]
    pub artillery_supply: Option<u8>,
    #[serde(default)]
    pub air_supply: Option<u8>,
    #[serde(default)]
    pub air_readiness_pct: u8,
    #[serde(default)]
    pub hq_rating: Option<u8>,
    #[serde(default)]
    pub reserve_class: Option<String>,
    #[serde(default)]
    pub engineers: bool,
    #[serde(default)]
    pub enemy_sam: bool,
}

impl LegacySideSupport {
    /// The old dumps did not limit air strikes by sorties: any number.
    fn to_support(&self) -> TacticalSupport {
        TacticalSupport {
            artillery_supply: self.artillery_supply,
            air_sorties: if self.air_supply.is_some() {
                u8::MAX
            } else {
                0
            },
            air_supply: self.air_supply,
            air_readiness_pct: self.air_readiness_pct,
            enemy_sam: self.enemy_sam,
            hq_rating: self.hq_rating,
            reserves: self.reserve_class.iter().cloned().collect(),
            engineers: self.engineers,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LegacySupport {
    #[serde(default)]
    pub attacker: LegacySideSupport,
    #[serde(default)]
    pub defender: LegacySideSupport,
}

fn role_ix(r: Role) -> usize {
    match r {
        Role::Attacker => 0,
        Role::Defender => 1,
    }
}

fn pick<'a>(rng: &mut Pcg32, mix: &'a [(String, u32)]) -> &'a str {
    let total: u32 = mix.iter().map(|m| m.1).sum::<u32>().max(1);
    let mut x = rng.next_u32() % total;
    for (t, w) in mix {
        if x < *w {
            return t;
        }
        x -= w;
    }
    mix.first().map_or("open", |m| m.0.as_str())
}

/// T-SCALE-01: a synthetic map by seed (night interpretation): the top half
/// from the defender's hex terrain, the bottom half from the attacker's, the
/// side columns from the neighbours; 2–3 key points in the top half (highest,
/// then fortified and villages, 2 apart); a canal across the middle if the
/// attack crosses one.
pub fn synthetic_map(rules: &TacRules, sc: &TacticalScenario, rng: &mut Pcg32) -> TacMap {
    let terrain_at = |dq: i32, dr: i32| {
        sc.area
            .iter()
            .find(|a| a.dq == dq && a.dr == dr)
            .map_or("plain".to_owned(), |a| a.terrain.clone())
    };
    let att = sc.units.iter().find(|u| u.role == Role::Attacker);
    let def_t = terrain_at(0, 0);
    let att_t = att.map_or(def_t.clone(), |u| terrain_at(u.dq, u.dr));
    let neighbours: Vec<String> = sc
        .area
        .iter()
        .filter(|a| a.dq != 0 || a.dr != 0)
        .map(|a| a.terrain.clone())
        .collect();
    synthetic_from(rules, &def_t, &att_t, &neighbours, sc.across_canal, rng)
}

/// T-SCALE-01: the synthetic map from strategic terrains: the defender's
/// hex (top half), the attacker's (bottom half), the neighbours (side
/// columns). Also the fallback of a historical battle without map data.
pub fn synthetic_from(
    rules: &TacRules,
    def_t: &str,
    att_t: &str,
    neighbours: &[String],
    across_canal: bool,
    rng: &mut Pcg32,
) -> TacMap {
    let (cols, rows) = (rules.map.cols, rules.map.rows);
    let (def_t, att_t) = (def_t.to_owned(), att_t.to_owned());
    let default_mix = rules
        .terrain_mix
        .get("default")
        .cloned()
        .unwrap_or_default();
    let mix_of = |t: &str| {
        rules
            .terrain_mix
            .get(t)
            .cloned()
            .unwrap_or_else(|| default_mix.clone())
    };
    let levels_of = |t: &str| {
        rules
            .hill_levels
            .get(t)
            .or_else(|| rules.hill_levels.get("default"))
            .copied()
            .unwrap_or((1, 1))
    };
    let mut cells = BTreeMap::new();
    for row in 0..rows {
        for col in 0..cols {
            let strategic = if col == 0 || col == cols - 1 {
                neighbours
                    .get(((row + col) as usize) % neighbours.len().max(1))
                    .cloned()
                    .unwrap_or_else(|| def_t.clone())
            } else if row < rows / 2 {
                def_t.clone()
            } else {
                att_t.clone()
            };
            let mix = mix_of(&strategic);
            let t = pick(rng, &mix).to_owned();
            let level = if t == "hill" {
                let (a, b) = levels_of(&strategic);
                a + (rng.next_u32() % u32::from(b.saturating_sub(a) + 1)) as u8
            } else {
                0
            };
            cells.insert(
                TacMap::at(col, row),
                Cell {
                    terrain: t,
                    level,
                    mine: false,
                    mine_known: false,
                },
            );
        }
    }
    let mut map = TacMap {
        cols,
        rows,
        cells,
        key_points: Vec::new(),
        canal: BTreeSet::new(),
        bridges: BTreeSet::new(),
    };
    let span = rules.map.key_points_max - rules.map.key_points_min + 1;
    let k = rules.map.key_points_min + (rng.next_u32() as usize % span);
    let mut cand: Vec<(i32, Hex)> = map
        .cells
        .iter()
        .filter(|(h, _)| {
            let (c, r) = TacMap::offset(**h);
            r >= 1 && r < rows / 2 && c >= 1 && c < cols - 1
        })
        .map(|(h, c)| {
            let bonus = match c.terrain.as_str() {
                "fortified" => 3,
                "village" => 2,
                "hill" => 1,
                _ => 0,
            };
            (i32::from(c.level) * 2 + bonus, *h)
        })
        .collect();
    cand.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (_, h) in cand {
        if map.key_points.len() >= k {
            break;
        }
        if map.key_points.iter().all(|p| p.distance(h) >= 2) {
            map.key_points.push(h);
        }
    }
    if across_canal {
        for col in 0..cols {
            let a = TacMap::at(col, rows / 2 - 1);
            for n in a.neighbors() {
                if TacMap::offset(n).1 >= rows / 2 && map.cells.contains_key(&n) {
                    map.add_canal(a, n);
                }
            }
        }
    }
    map
}

/// T-UNIT-01: a brigade → battalions and companies. Strength split evenly,
/// the remainder to the first ones (10 → 4, 3, 3); extra companies 1 step.
pub fn breakdown(rules: &TacRules, u: &TacticalUnit, tech: &TechLevels) -> Vec<(String, u8)> {
    let Some(b) = rules.breakdown.get(&u.class) else {
        return Vec::new();
    };
    let n = b.battalions.len().max(1) as u8;
    let base = u.strength / n;
    let rest = u.strength % n;
    let mut out: Vec<(String, u8)> = b
        .battalions
        .iter()
        .enumerate()
        .map(|(i, k)| (k.clone(), base + u8::from((i as u8) < rest)))
        .filter(|(_, s)| *s > 0)
        .collect();
    for k in &b.extra {
        out.push((k.clone(), rules.extra_steps));
    }
    if let Some(x) = &b.extra_if_antitank {
        if tech.level(TechBranch::Antitank).unwrap_or(1) >= x.level {
            out.push((x.kind.clone(), rules.extra_steps));
        }
    }
    out
}

/// Starting hexes: the defender in the top half around the key points, the
/// attacker on the bottom rows.
fn spots(map: &TacMap, role: Role, n: usize) -> Vec<Hex> {
    let (cols, rows) = (map.cols, map.rows);
    let mut cand: Vec<Hex> = map.cells.keys().copied().collect();
    match role {
        Role::Defender => {
            let kp = map.key_points.clone();
            cand.retain(|h| TacMap::offset(*h).1 < rows / 2);
            cand.sort_by_key(|h| (kp.iter().map(|k| k.distance(*h)).min().unwrap_or(0), *h));
        }
        Role::Attacker => {
            cand.retain(|h| TacMap::offset(*h).1 >= rows - 3);
            cand.sort_by_key(|h| {
                let (c, r) = TacMap::offset(*h);
                ((rows - 1 - r) * cols + (c - cols / 2).abs(), *h)
            });
        }
    }
    cand.into_iter().take(n).collect()
}

struct Builder<'a> {
    rules: &'a TacRules,
    data: &'a GameData,
    sc: &'a TacticalScenario,
    units: BTreeMap<u32, TacUnit>,
    next: u32,
}

impl Builder<'_> {
    fn tech(&self, role: Role) -> TechLevels {
        self.sc
            .sides
            .iter()
            .find(|s| s.role == role)
            .map(|s| s.tech.clone())
            .unwrap_or_default()
    }

    fn stats(&self, class: &str, role: Role) -> Result<ceasefire_core::tech::UnitStats, TacError> {
        let c = self
            .data
            .units
            .get(class)
            .map_err(|e| TacError::Data(e.to_string()))?;
        self.data
            .tech
            .unit_stats(c, &self.tech(role))
            .map_err(|e| TacError::Data(e.to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        map: &TacMap,
        role: Role,
        kind: &str,
        steps: u8,
        src: &TacticalUnit,
        hex: Hex,
        arrives: Option<u32>,
    ) -> Result<(), TacError> {
        let k = self.rules.kind(kind)?;
        let st = self.stats(&k.class, role)?;
        let start = map
            .cell(hex)
            .and_then(|c| self.rules.terrain.get(&c.terrain))
            .map_or(0, |t| t.start_entrench);
        let entrench = if role == Role::Defender && arrives.is_none() {
            src.entrenchment.min(self.rules.entrench.max).max(start)
        } else {
            start
        };
        let id = self.next;
        self.next += 1;
        self.units.insert(
            id,
            TacUnit {
                id,
                role,
                kind: kind.to_owned(),
                attack_soft: if k.has("armor_only") {
                    0.0
                } else {
                    st.attack.soft
                },
                attack_hard: st.attack.hard,
                defense: st.defense.ground.unwrap_or(1.0),
                air_defense: st.defense.air,
                armor: k.has("armor"),
                steps,
                damage: 0,
                readiness_pct: src.readiness_pct,
                exp_stars: (src.exp / 100) as u8,
                entrench,
                hex,
                arrives,
                revealed_until: 0,
                suppressed: false,
                hit_this_turn: false,
                hit_in_own_phase: false,
                moved_this_turn: false,
                overwatch: false,
                activated: false,
                name: None,
            },
        );
        Ok(())
    }
}

/// Attack, defense and air defense of a strategic class with a side's
/// technology (T-UNIT-02).
pub(crate) fn class_stats(
    data: &GameData,
    class: &str,
    tech: &TechLevels,
) -> Result<ceasefire_core::tech::UnitStats, TacError> {
    let c = data
        .units
        .get(class)
        .map_err(|e| TacError::Data(e.to_string()))?;
    data.tech
        .unit_stats(c, tech)
        .map_err(|e| TacError::Data(e.to_string()))
}

/// T-SUP-02: calls by the sources' supply (artillery, air — by day, with
/// ready aircraft, no more than the sorties), `mortar` calls, +1 any from an
/// HQ rating ≥ 8; the attacks of the artillery, aircraft and mortars with the
/// side's technology.
pub fn support_calls(
    rules: &TacRules,
    data: &GameData,
    tech: &TechLevels,
    side: &ceasefire_core::tactical::TacticalSupport,
    night: bool,
    mortar: u8,
) -> Result<Support, TacError> {
    let (arty, _) = side
        .artillery_supply
        .map_or((0, 0), |x| rules.support.band(x));
    let (_, air) = side.air_supply.map_or((0, 0), |x| rules.support.band(x));
    let art = class_stats(data, "artillery", tech)?;
    let air_st = class_stats(data, "strike", tech)?;
    let inf = class_stats(data, "infantry", tech)?;
    Ok(Support {
        artillery: arty,
        mortar,
        air: if night || side.air_readiness_pct < rules.support.air_min_readiness_pct {
            0
        } else {
            air.min(side.air_sorties)
        },
        any: u8::from(
            side.hq_rating
                .is_some_and(|r| r >= rules.support.hq_bonus_rating),
        ),
        enemy_sam: side.enemy_sam,
        artillery_soft: art.attack.soft,
        artillery_hard: art.attack.hard,
        air_soft: air_st.attack.soft,
        air_hard: air_st.attack.hard,
        mortar_soft: inf.attack.soft,
        mortar_hard: inf.attack.soft * 0.5,
    })
}

/// Builds the battle from a snapshot; `seed` fixes the map and the dice
/// (T-RES-04).
pub fn build_battle(
    rules: Arc<TacRules>,
    data: &GameData,
    input: &BattleInput,
    seed: u64,
    mode: TurnMode,
) -> Result<Battle, TacError> {
    let sc = &input.scenario;
    // Small seeds (1, 2, …) give correlated first draws: mix the seed first.
    let seed = crate::battle::reference_seeds(seed, 1)[0];
    let mut rng = Pcg32::new(seed, 0x7ac7);
    let mut map = synthetic_map(&rules, sc, &mut rng);
    let mut b = Builder {
        rules: &rules,
        data,
        sc,
        units: BTreeMap::new(),
        next: 1,
    };
    let mut support = [Support::default(), Support::default()];
    for role in [Role::Attacker, Role::Defender] {
        let Some(src) = sc.units.iter().find(|u| u.role == role) else {
            continue;
        };
        let tech = b.tech(role);
        let parts = breakdown(&rules, src, &tech);
        let places = spots(&map, role, parts.len());
        for ((kind, steps), hex) in parts.iter().zip(places) {
            b.add(&map, role, kind, *steps, src, hex, None)?;
        }
        let side = input.side_support(role);
        // T-SUP-01: a reserve battalion from an adjacent brigade, side edge, turn 3.
        if let Some(class) = side.reserves.first() {
            let fake = TacticalUnit {
                class: class.clone(),
                strength: 10,
                ..src.clone()
            };
            if let Some((kind, steps)) = breakdown(&rules, &fake, &tech).into_iter().next() {
                let row = match role {
                    Role::Attacker => map.rows - 3,
                    Role::Defender => 2,
                };
                b.add(
                    &map,
                    role,
                    &kind,
                    steps,
                    src,
                    TacMap::at(0, row),
                    Some(rules.reserve.arrival_turn),
                )?;
            }
        }
        let mortar = rules.breakdown.get(&src.class).map_or(0, |bd| {
            bd.support.iter().filter(|x| *x == "mortar").count() as u8
        });
        support[role_ix(role)] = support_calls(&rules, data, &tech, &side, sc.night, mortar)?;
    }
    let support_of = |role: Role| input.side_support(role);
    // T-SUP-01: the defender's engineers lay 1–2 hidden minefields on the approach.
    if support_of(Role::Defender).engineers {
        let span = rules.mines.fields_max - rules.mines.fields_min + 1;
        let n = rules.mines.fields_min + (rng.next_u32() as usize % span);
        let row = map.rows / 2;
        let mut cols: Vec<i32> = (1..map.cols - 1).collect();
        for i in 0..n {
            if cols.is_empty() {
                break;
            }
            let c = cols.remove(rng.next_u32() as usize % cols.len());
            let h = TacMap::at(c, row + (i as i32 % 2));
            if b.units.values().all(|u| u.hex != h) {
                if let Some(cell) = map.cells.get_mut(&h) {
                    cell.mine = true;
                }
            }
        }
    }
    // The attacker's engineers can bridge the canal.
    if support_of(Role::Attacker).engineers && sc.across_canal {
        if let Some(src) = sc.units.iter().find(|u| u.role == Role::Attacker) {
            let taken: BTreeSet<Hex> = b.units.values().map(|u| u.hex).collect();
            let hex = spots(&map, Role::Attacker, 30)
                .into_iter()
                .find(|h| !taken.contains(h))
                .unwrap_or(TacMap::at(map.cols - 1, map.rows - 1));
            b.add(
                &map,
                Role::Attacker,
                "engineer_co",
                rules.extra_steps,
                src,
                hex,
                None,
            )?;
        }
    }
    let max_turns = match sc.origin {
        Origin::Campaign { .. } => rules.turns.campaign,
        Origin::Standalone { .. } => rules.turns.historical,
    };
    let control = map
        .key_points
        .iter()
        .map(|h| (*h, Role::Defender))
        .collect();
    let units = b.units;
    map.validate(&rules)?;
    let mut battle = Battle {
        rules: Arc::clone(&rules),
        map,
        units,
        turn: 1,
        max_turns,
        night: sc.night,
        mode,
        active: Role::Attacker,
        passed: [false; 2],
        activations: 0,
        smoke: BTreeMap::new(),
        lit: BTreeMap::new(),
        fired_from: BTreeMap::new(),
        control,
        steps_lost: [0, 0],
        support,
        pending_bridges: Vec::new(),
        rng: Pcg32::new(seed, 0xba77),
        result: None,
        log: Vec::new(),
        reference: None,
    };
    let mut ev = Vec::new();
    battle.start_turn(&mut ev);
    Ok(battle)
}
