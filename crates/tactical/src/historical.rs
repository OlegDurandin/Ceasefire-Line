//! T-MODE-02: historical battles — standalone scenarios of 8 turns
//! (T-SCALE-02) with orders of battle from sources: every unit is given by
//! hand (kind, steps, place, arrival) with its source and whether it is
//! confirmed, like `source` / `confirmed` in the strategic scenarios. The map
//! comes from `mapgen tactical` (T-SCALE-01); without it — the synthetic map
//! by seed. Key points are set by hand (T-SCALE-01).

use std::collections::BTreeMap;
use std::sync::Arc;

use ceasefire_core::data::GameData;
use ceasefire_core::hex::Hex;
use ceasefire_core::rng::Pcg32;
use ceasefire_core::tactical::{Role, TacticalSupport};
use ceasefire_core::tech::TechLevels;
use serde::{Deserialize, Serialize};

use crate::battle::{Battle, Support, TacUnit, TurnMode};
use crate::map::{TacMap, TacMapFile};
use crate::rules::TacRules;
use crate::setup::{class_stats, support_calls, synthetic_from};
use crate::TacError;

/// Where the battle lies on a strategic map (for reference and the fallback map).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrategicRef {
    pub scenario: String,
    /// The battle hex and the attacker's hex, offset [col, row].
    pub hex: [i32; 2],
    pub attacker_hex: [i32; 2],
    /// Strategic terrains for the synthetic fallback map (defender, attacker).
    pub terrain: [String; 2],
}

/// A hand correction of the generated map (1967 instead of today's OSM,
/// fortified positions).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainOverride {
    pub cell: [i32; 2],
    pub terrain: String,
    #[serde(default)]
    pub level: Option<u8>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyPoint {
    pub cell: [i32; 2],
    /// Locale key of the place's name.
    pub name: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistSide {
    pub side: u8,
    pub role: Role,
    pub nation: String,
    /// Locale key of the side's name.
    pub name: String,
    #[serde(default)]
    pub tech: TechLevels,
    /// T-SUP-01/02: the same fields as a campaign snapshot's support.
    #[serde(default)]
    pub support: TacticalSupport,
    /// Mortar calls (T-SUP-01: an own infantry brigade gives one).
    #[serde(default)]
    pub mortar: u8,
    /// Where the side's support comes from (sources).
    #[serde(default)]
    pub support_source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistUnit {
    pub role: Role,
    /// Locale key of the unit's name.
    pub name: String,
    /// `data/tactical.json` unit kind.
    pub kind: String,
    /// Strategic class for attack and defense; the kind's class if absent.
    #[serde(default)]
    pub class: Option<String>,
    pub steps: u8,
    pub readiness_pct: u8,
    #[serde(default)]
    pub exp_stars: u8,
    #[serde(default)]
    pub entrench: u8,
    pub cell: [i32; 2],
    /// Enters the map at the start of this turn (reserves).
    #[serde(default)]
    pub arrives: Option<u32>,
    pub source: String,
    pub confirmed: bool,
}

/// `data/tactical/<id>/battle.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoricalBattle {
    #[serde(default, rename = "_comment", skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    pub id: String,
    /// Locale keys: title, briefing, reference text.
    pub title: String,
    pub briefing: String,
    /// Locale key of the short on-screen briefing (goal and 2–3 lines; the
    /// full text behind «Подробнее», T-UI-01).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub reference: String,
    pub date: String,
    /// Local time of turn 1; each turn is one hour (T-SCALE-02).
    pub start_hour: u32,
    #[serde(default)]
    pub turns: Option<u32>,
    #[serde(default)]
    pub night: bool,
    pub seed: u64,
    /// The generated map file next to battle.json; none — synthetic by seed.
    #[serde(default)]
    pub map: Option<String>,
    pub strategic: StrategicRef,
    #[serde(default)]
    pub terrain: Vec<TerrainOverride>,
    pub key_points: Vec<KeyPoint>,
    /// Hidden minefields (T-SUP-01: the defender's engineers).
    #[serde(default)]
    pub mines: Vec<[i32; 2]>,
    #[serde(default)]
    pub mines_source: String,
    pub sides: Vec<HistSide>,
    pub units: Vec<HistUnit>,
    pub sources: Vec<String>,
}

impl HistoricalBattle {
    pub fn from_json(json: &str) -> Result<Self, TacError> {
        serde_json::from_str(json).map_err(|e| TacError::Data(format!("battle.json: {e}")))
    }

    pub fn side(&self, role: Role) -> Option<&HistSide> {
        self.sides.iter().find(|s| s.role == role)
    }

    /// Locale keys the battle names (checked by `sim check-data`).
    pub fn text_keys(&self) -> Vec<&str> {
        let mut k = vec![
            self.title.as_str(),
            self.briefing.as_str(),
            self.reference.as_str(),
        ];
        k.extend(self.summary.as_deref());
        k.extend(self.key_points.iter().map(|p| p.name.as_str()));
        k.extend(self.sides.iter().map(|s| s.name.as_str()));
        k.extend(self.units.iter().map(|u| u.name.as_str()));
        k
    }

    /// The map: the generated file with the hand corrections, or the
    /// synthetic one by seed; key points set by hand.
    pub fn build_map(
        &self,
        rules: &TacRules,
        file: Option<&TacMapFile>,
        rng: &mut Pcg32,
    ) -> Result<TacMap, TacError> {
        let mut map = match file {
            Some(f) => f.to_map(rules)?,
            None => synthetic_from(
                rules,
                &self.strategic.terrain[0],
                &self.strategic.terrain[1],
                &[],
                false,
                rng,
            ),
        };
        let on_map = |c: [i32; 2], what: &str| {
            let h = TacMap::at(c[0], c[1]);
            if map.cells.contains_key(&h) {
                Ok(h)
            } else {
                Err(TacError::Data(format!("{what} {c:?} is off the map")))
            }
        };
        let mut fixes = Vec::new();
        for o in &self.terrain {
            rules.terrain(&o.terrain)?;
            fixes.push((on_map(o.cell, "terrain override")?, o));
        }
        let mut points = Vec::new();
        for k in &self.key_points {
            points.push(on_map(k.cell, "key point")?);
        }
        let mut mines = Vec::new();
        for m in &self.mines {
            mines.push(on_map(*m, "mine")?);
        }
        for (h, o) in fixes {
            if let Some(c) = map.cells.get_mut(&h) {
                c.terrain = o.terrain.clone();
                if let Some(l) = o.level {
                    c.level = l.min(3);
                }
            }
        }
        for h in mines {
            if let Some(c) = map.cells.get_mut(&h) {
                c.mine = true;
            }
        }
        map.key_points = points;
        map.validate(rules)?;
        Ok(map)
    }
}

/// Builds the historical battle; `seed` fixes the dice (T-RES-04) and, with
/// no map file, the synthetic map.
pub fn build_historical(
    rules: Arc<TacRules>,
    data: &GameData,
    hb: &HistoricalBattle,
    file: Option<&TacMapFile>,
    seed: u64,
    mode: TurnMode,
) -> Result<Battle, TacError> {
    let mixed = crate::battle::reference_seeds(seed, 1)[0];
    let mut rng = Pcg32::new(mixed, 0x7ac7);
    let map = hb.build_map(&rules, file, &mut rng)?;
    let mut units = BTreeMap::new();
    let mut taken = std::collections::BTreeSet::new();
    for (i, u) in hb.units.iter().enumerate() {
        let id = i as u32 + 1;
        let k = rules.kind(&u.kind)?;
        let side = hb
            .side(u.role)
            .ok_or_else(|| TacError::Data(format!("no side for {:?}", u.role)))?;
        let class = u.class.as_deref().unwrap_or(&k.class);
        let st = class_stats(data, class, &side.tech)?;
        let hex = TacMap::at(u.cell[0], u.cell[1]);
        let cell = map
            .cell(hex)
            .ok_or_else(|| TacError::Data(format!("unit {} is off the map", u.name)))?;
        if u.arrives.is_none() && !taken.insert(hex) {
            return Err(TacError::Data(format!(
                "two units start at {:?} ({})",
                u.cell, u.name
            )));
        }
        let start = rules.terrain(&cell.terrain)?.start_entrench;
        let entrench = if u.role == Role::Defender && u.arrives.is_none() {
            u.entrench.min(rules.entrench.max).max(start)
        } else {
            start
        };
        units.insert(
            id,
            TacUnit {
                id,
                role: u.role,
                kind: u.kind.clone(),
                attack_soft: if k.has("armor_only") {
                    0.0
                } else {
                    st.attack.soft
                },
                attack_hard: st.attack.hard,
                defense: st.defense.ground.unwrap_or(1.0),
                air_defense: st.defense.air,
                armor: k.has("armor"),
                steps: u.steps,
                damage: 0,
                readiness_pct: u.readiness_pct,
                exp_stars: u.exp_stars,
                entrench,
                hex,
                arrives: u.arrives,
                revealed_until: 0,
                suppressed: false,
                hit_this_turn: false,
                hit_in_own_phase: false,
                moved_this_turn: false,
                overwatch: false,
                activated: false,
                name: Some(u.name.clone()),
            },
        );
    }
    let mut support = [Support::default(), Support::default()];
    for (i, role) in [Role::Attacker, Role::Defender].into_iter().enumerate() {
        if let Some(s) = hb.side(role) {
            support[i] = support_calls(&rules, data, &s.tech, &s.support, hb.night, s.mortar)?;
        }
    }
    let control = map
        .key_points
        .iter()
        .map(|h| (*h, Role::Defender))
        .collect();
    let mut battle = Battle {
        max_turns: hb.turns.unwrap_or(rules.turns.historical),
        rules,
        map,
        units,
        turn: 1,
        night: hb.night,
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
        rng: Pcg32::new(mixed, 0xba77),
        result: None,
        log: Vec::new(),
        reference: None,
    };
    let mut ev = Vec::new();
    battle.start_turn(&mut ev);
    Ok(battle)
}

/// The key point at a hex, if any (for names on screen).
pub fn key_point_at(hb: &HistoricalBattle, h: Hex) -> Option<&KeyPoint> {
    hb.key_points
        .iter()
        .find(|k| TacMap::at(k.cell[0], k.cell[1]) == h)
}
