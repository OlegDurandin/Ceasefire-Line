//! Weights of the AI (`data/ai.json`) and the scenario's hints
//! (`scenario.json` → `ai`). Both are data, so tuning needs no rebuild.

use std::collections::BTreeMap;

use ceasefire_core::hex::Hex;
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_core::side::SideId;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AttackWeights {
    /// Minimum attack score (in the attacker's MPP per step) at aggressiveness 0 and 1.
    pub min_score_defensive: f64,
    pub min_score_aggressive: f64,
    /// Bonus (in the defender's MPP per step) when the defender is likely to retreat.
    pub retreat_bonus: f64,
    /// Bonus (in the attacker's MPP per step) for hitting a unit on an objective.
    pub objective_bonus: f64,
    /// Bonus (in the attacker's MPP per step) for a defender already attacked this phase.
    pub focus_bonus: f64,
    /// R-NM-01, R-NM-02 (stage 4b step 8.0b): share of the VP price of a lost
    /// step in the exchange — an enemy step counts
    /// `1 − w + w × vp(enemy step) / vp(own step)` of its MPP, where vp(step)
    /// = the side's `loss_sensitivity` / `steps_per_loss` + the VP the
    /// opponent gets per step (`vp_per_enemy_step`). 0 — MPP only (before 8.0b).
    #[serde(default)]
    pub nm_weight: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdvanceWeights {
    pub max_adjacent_enemies: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MoveWeights {
    pub goal_weight: f64,
    pub terrain_weight: f64,
    pub entrench_weight: f64,
    pub threat_weight: f64,
    pub support_weight: f64,
    pub objective_bonus: f64,
    pub contact_bonus: f64,
    pub enemy_hex_bonus: f64,
    pub min_gain: f64,
    pub influence_radius: u32,
    pub defend_radius: u32,
    /// Aggressiveness from which a side attacks objectives instead of holding.
    pub attack_from_aggressiveness: f64,
    /// Own HQs keep at least this many hexes from enemy ground units, if the
    /// attachment radius (R-HQ-01) and the HQ's supply bonus (R-SUP-02) allow
    /// (step 7, «оборона»); 0 = off (default until the designer decides).
    pub hq_min_enemy_distance: u32,
    /// R-AI-01 «следующая цель»: × on the value of the next objective of the
    /// hint `sequence`; each attacking unit picks the objective not held with
    /// the best value × this / (1 + distance), so a dearer objective draws
    /// more units (rebalancing 2026-11-28; before, the sequence alone decided).
    #[serde(default = "default_sequence_weight")]
    pub sequence_weight: f64,
    /// R-AI-01 role «Рывок»: a tank or mech brigade whose goal is an objective
    /// not held at least this many hexes away goes round enemy ZOC and fights
    /// only what bars its way (rebalancing 2026-11-28).
    #[serde(default = "default_dash_min_distance")]
    pub dash_min_distance: u32,
    /// «Рывок»: a hex in enemy ZOC counts as this many hexes further from the goal.
    #[serde(default = "default_dash_zoc_penalty")]
    pub dash_zoc_penalty: f64,
}

fn default_max_destinations() -> usize {
    12
}

fn default_dash_min_distance() -> u32 {
    4
}

fn default_dash_zoc_penalty() -> f64 {
    2.0
}

fn default_sequence_weight() -> f64 {
    4.0
}

/// R-AI-01 «поиск котлов».
#[derive(Debug, Clone, Deserialize)]
pub struct PocketWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    /// Pocket operations on (stage 4 step 7, off until tuned: the AI keeps
    /// its step 6 behaviour; the dependency map still guides tanks).
    pub enabled: bool,
    /// K: chokepoint candidates per phase.
    pub candidates: usize,
    /// At most this many chokepoints in one pocket (pincers).
    pub max_pincers: usize,
    /// Phases of supply inertia (R-SUP-05) the trial recount looks ahead.
    pub lookahead_phases: u8,
    /// A unit counts as cut off at this unit supply or less.
    pub cut_supply_max: u8,
    /// × for units whose supply drops to 0.
    pub zero_supply_mult: f64,
    /// At most this many pocket operations per phase.
    pub max_operations: usize,
    /// A pocket worth less than this V is not an operation.
    pub min_value: f64,
    /// Reachability of a chokepoint: this phase / within two phases.
    pub reach_now: f64,
    pub reach_two_phases: f64,
    /// VP per unit of enemy threat at a chokepoint (expected own losses), subtracted.
    pub loss_weight: f64,
    /// «Сковывание»: infantry and artillery within this many hexes of a cut unit keep contact.
    pub pin_radius: u32,
    /// «Добивание»: attack bonus (attacker's MPP per step) on targets at supply 0.
    pub finish_bonus: f64,
    /// No move may end where own supply in a phase drops below this, except on a chokepoint.
    pub min_own_supply: u8,
    /// R-AI-01 common currency: an operation is taken at this expected VP gain or more.
    pub min_vp: f64,
    /// «Добивание» (with R-COMBAT-05 on): steps our attacks take per phase from a unit at supply 0.
    pub finish_steps_per_phase: f64,
    /// Enemy phases counted when the scenario has no last turn.
    pub horizon_phases: u32,
    /// Breakthrough: units that could move next to a defender, tried per sector.
    pub breach_movers: usize,
    /// × P(breach) when the way on is ZOC-to-ZOC (neighbours must be weakened first).
    pub breach_closed_exit: f64,
    /// A sector below this P(breach) is not attacked (no burning tanks head-on).
    pub breach_min_p: f64,
    /// A fresh operation replaces a carried one only if worth this much more (0.25 = 25%).
    pub switch_margin: f64,
    /// A unit leaves its operation at unit supply ≤ this or strength ≤ `drop_strength`.
    pub drop_supply: u8,
    pub drop_strength: u8,
}

/// Step 7 item 6: position terms of the hex score, weights for the tournament.
#[derive(Debug, Clone, Deserialize)]
pub struct PositionWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    /// Tanks and mechs: × D(h) / max D — enemy steps (by price) whose supply the hex cuts.
    pub w_cut: f64,
    /// × steps / 10 of enemy units at supply 0 next to the hex.
    pub w_pocket: f64,
    /// − × own steps / 10 in a hex whose supply drops to the cut band if the
    /// enemy takes a threatened own chokepoint.
    pub w_risk: f64,
    /// + for a ground unit on an own chokepoint.
    pub w_choke: f64,
    /// ± seeded spread of each weight per game and side.
    pub jitter: f64,
}

/// R-AI-01 «Отход» (designer decision 2026-11-27): exits in the common currency.
#[derive(Debug, Clone, Deserialize)]
pub struct RetreatWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub enabled: bool,
    /// × the exit value per own phase beyond this one the unit needs to get there.
    pub per_phase: f64,
    /// × the exit value when the way passes hexes a closing pocket would cut.
    pub cut_way: f64,
    /// A unit within this many hexes of a withdrawing unit's way can be its rearguard.
    pub rearguard_radius: u32,
    /// Rearguard value: this share of the exit VP of the units whose way it covers.
    pub rearguard_share: f64,
}

/// R-AI-01 «осада» (stage 4b step 8.0c, designer decision 2026-11-30): a
/// fortress objective (stronghold terrain, an enemy unit on it) is cut off
/// from the enemy's main sources, besieged, then assaulted.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SiegeWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    /// Ring hexes are looked for this close to the fortress.
    #[serde(default)]
    pub radius: u32,
    /// At most this many ring hexes.
    #[serde(default)]
    pub max_ring: usize,
    /// Own units this close to the fortress take part in the siege.
    #[serde(default)]
    pub reach: u32,
    /// The assault starts once the garrison's supply is 0 or its
    /// entrenchment is at most this.
    #[serde(default)]
    pub assault_entrenchment: u8,
    /// Bonus (in the attacker's MPP per step) for an attack on a besieged
    /// garrison ready for the assault.
    #[serde(default)]
    pub assault_bonus: f64,
}

/// R-AI-01 «сектора», R-MOVE-05: reserves between sectors (stage 4 step 7).
#[derive(Debug, Clone, Deserialize)]
pub struct TransferWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub enabled: bool,
    /// Enemy ground units this close to a sector's hexes threaten it.
    pub threat_radius: u32,
    /// A sector needs help when its threat exceeds its forces × this.
    pub need_ratio: f64,
    pub max_per_phase: u32,
    /// Stage 4b step 7: an attacking side's sector with an objective it can
    /// take now needs forces of this × the active enemy power there (0 = off).
    #[serde(default)]
    pub attack_ratio: f64,
    /// R-AI-02 (stage 4b step 7): a reserve tries the route to at most this
    /// many destinations (free hexes of the needy sector nearest the enemy).
    #[serde(default = "default_max_destinations")]
    pub max_destinations: usize,
    /// Stage 4b step 8.0b: a sector holding an objective of a side's
    /// `sequence` that side can take now gives no reserves (both sides).
    #[serde(default)]
    pub hold_objectives: bool,
    /// Designer decision 2026-12-02 «мягкое удержание цели»: with
    /// `hold_objectives`, a sector holding an objective still gives reserves
    /// beyond the garrison it needs (defence: its defensive need; attack:
    /// `attack_ratio` × the enemy near the objective it can take); a unit on
    /// an objective hex never leaves.
    #[serde(default)]
    pub soft_hold: bool,
}

/// Step 7 item 5 «защита своих горловин» (R-AI-01, the side's own pockets).
#[derive(Debug, Clone, Deserialize)]
pub struct DefendWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub enabled: bool,
    /// Own chokepoint candidates per phase.
    pub candidates: usize,
    /// A chokepoint counts when the own units depending on it weigh at least
    /// this share of all own units (strength × price).
    pub min_share: f64,
    /// It is threatened when an enemy ground unit is within this many hexes.
    pub threat_radius: u32,
    /// A reserve goes to it from at most this many hexes away.
    pub guard_radius: u32,
    /// At most this many chokepoints get a reserve per phase.
    pub max_guards: usize,
}

/// R-AI-01 п. 3 «экономика» (stage 4 step 7): MPP in expected VP.
#[derive(Debug, Clone, Deserialize)]
pub struct EconomyWeights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    /// ± seeded spread of each candidate's value per game (standard jitter).
    pub jitter: f64,
    /// × the value of a non-mobile class bought for a pocket operation.
    pub non_mobile_op_fit: f64,
    /// Own units this close to the attacked objective share its VP.
    pub attack_radius: u32,
    /// A purchase is worth nothing with fewer own phases left after it arrives.
    pub min_phases_after_arrival: u32,
    /// A boost is worth nothing if it is ready later than this many turns before the end.
    pub boost_turns_before_end: u32,
}

/// `data/ai.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct AiParams {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    pub default_aggressiveness: f64,
    /// ± seeded spread of each side's aggressiveness per game: the AI does not
    /// play the same plan every game (designer decision 2026-11-26).
    pub aggressiveness_jitter: f64,
    pub max_commands_per_phase: u32,
    pub attack: AttackWeights,
    pub advance: AdvanceWeights,
    #[serde(rename = "move")]
    pub moves: MoveWeights,
    pub economy: EconomyWeights,
    pub pockets: PocketWeights,
    pub defend: DefendWeights,
    pub transfer: TransferWeights,
    pub position: PositionWeights,
    pub retreat: RetreatWeights,
    #[serde(default)]
    pub siege: SiegeWeights,
    /// AI v2 (R-AI-01, R-MODE-02): behaviours of player `v2` only; absent in
    /// the base of `ai.json` — everything off, v1 plays as before.
    #[serde(default)]
    pub v2: V2Weights,
    #[serde(default)]
    pub air: AirWeights,
    #[serde(default)]
    pub fog: crate::FogWeights,
}

/// R-AIR-03 (stage 5): how the AI weighs SAM fire on its sorties.
#[derive(Debug, Clone, Deserialize)]
pub struct AirWeights {
    /// Priority sorties that are not scored by the exchange (a bridge, the
    /// engineer of a bridge being built, R-MOVE-02) fly only if the umbrella
    /// over the target costs at most this many steps (expected).
    pub max_priority_sam_losses: f64,
}

impl Default for AirWeights {
    fn default() -> Self {
        Self {
            max_priority_sam_losses: 1.0,
        }
    }
}

/// AI v2 (designer task 2026-12-01): the attacking AI turns its MPP and the
/// difficulty bonuses into the offensive. Every field off by default (v1).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct V2Weights {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    /// R-AI-01: at most this many mobile brigades per phase exploit an open
    /// route to a pass in the scenario's existing objective sequence.
    #[serde(default)]
    pub exploitation_units: usize,
    /// Distance from a held approach objective at which a brigade can join.
    #[serde(default)]
    pub exploitation_range: u32,
    /// Estimated delay in half AP through a defended edge of a future route.
    /// Zero limits the route search to currently open edges.
    #[serde(default)]
    pub exploitation_contested_ap_halves: u32,
    /// The exploitation also takes a free-standing mobile brigade out of the
    /// plan's roles: a pocket ring (envelopment, holding a chokepoint) and the
    /// defence of own chokepoints (guard, withdrawal). Garrisons of held
    /// objectives stay (`keep_objectives`). Off — only brigades without a role.
    #[serde(default)]
    pub exploitation_from_roles: bool,
    /// The supply floor of an exploitation move: the hex's projected own
    /// supply a phase later (as `pockets.min_own_supply`, which applies while
    /// this is `None`). The brigade in the depth accepts the risk.
    #[serde(default)]
    pub exploitation_min_supply: Option<u8>,
    /// Only a pass with an exit of the enemy (R-NM-02, open or still closed)
    /// within this many hexes is a target: the operation cuts the enemy's
    /// withdrawal. `None` — every pass of the sequence.
    #[serde(default)]
    pub exploitation_exit_radius: Option<u32>,
    /// R-AI-01 «смена в кольце» (designer decision 2026-12-13): a mobile
    /// brigade holding a pocket chokepoint leaves for the exploitation only
    /// when a free unit without the exploitation tag (infantry, paratroopers)
    /// takes the chokepoint over the same phase; the ring stays closed.
    #[serde(default)]
    pub ring_relief: bool,
    /// R-AI-01 «добивание котла по логике осады»: an encircled enemy unit
    /// (hex supply 0, or cut by an operation with entrenchment at most
    /// `siege.assault_entrenchment`) gets the siege assault bonus, and the
    /// side's infantry and artillery near it keep contact (`pin`).
    #[serde(default)]
    pub pocket_assault: bool,
    /// A brigade within this many hexes of an objective of the attacking
    /// side's sequence not yet held (not a pass) keeps storming it instead of
    /// joining the exploitation. `None` — no such brigade is kept.
    #[serde(default)]
    pub exploitation_storm_radius: Option<u32>,
    /// R-AI-01 п. 3, R-ECO-02: a worn unit at this strength or less is
    /// refitted even when the plan has it attacking (`reinforce_locks`: a
    /// weak attack is worth less than its steps back); 0 = off (v1).
    #[serde(default)]
    pub refit_strength: u8,
    /// R-ECO-02, R-MODE-02: a unit with at least this experience (hundredths
    /// of a star — the difficulty bonus) takes elite steps, which keep it,
    /// instead of green ones, which dilute it; 0 = off (v1).
    #[serde(default)]
    pub elite_from_exp: u16,
    /// R-AI-01, R-MODE-02: the attack bar (attacker's MPP per step) falls by
    /// this per difficulty bonus unit of the side — a star of experience,
    /// 10 points of readiness: with the bonuses the AI attacks more readily.
    #[serde(default)]
    pub bar_per_bonus: f64,
    /// R-AI-01 «время»: in the side's last `deadline_phases` own phases the
    /// attack bar falls by `deadline_bar` — the objectives are taken now or never.
    #[serde(default)]
    pub deadline_phases: u32,
    #[serde(default)]
    pub deadline_bar: f64,
    /// R-AI-01 «удержание целей»: a unit on an own objective with an enemy
    /// ground unit within `move.defend_radius` is its garrison — it neither
    /// moves off nor advances out after an attack (v1 could leave it empty).
    #[serde(default)]
    pub keep_objectives: bool,
    /// `keep_objectives` for every side, not only the attacking one (with a
    /// `sequence` in the hints): the defender's garrisons made the arab side
    /// of «Шестидневная война» much stronger (v1 against v2 24% for Israel).
    #[serde(default)]
    pub keep_objectives_all: bool,
    /// R-AI-01 «следующая цель»: `move.goal_weight` and `attack.objective_bonus`
    /// of the attacking side — the one with a `sequence` in the scenario's
    /// hints; the other sides keep the file's weights (0 = the file's for all).
    #[serde(default)]
    pub attacker_goal_weight: f64,
    #[serde(default)]
    pub attacker_objective_bonus: f64,
    /// R-AI-01, R-COMBAT-03 «наступающая сторона: выбор атак» (designer
    /// decision 2026-12-02): the attacking side attacks only when the
    /// forecast's expected enemy losses, in its MPP weighed by
    /// `attack.nm_weight`, are at least this many times its own expected
    /// losses in MPP — bonuses (objective, retreat, focus) rank the attacks
    /// that pass, they do not lift a bad exchange over the bar; 0 = off (v1).
    #[serde(default)]
    pub min_exchange: f64,
    /// R-AI-01 «поиск котлов» for the attacking side: the share of the
    /// attacked objective's VP an operation pays per unit it takes is
    /// reduced by this fraction (0 = as v1, 1 — an encirclement is not
    /// weighed against the frontal push on the objective).
    #[serde(default)]
    pub attacker_pocket_discount: f64,
    /// R-AI-01 «охват прежде лобовых атак»: a tank or mech brigade of the
    /// attacking side sent to an operation's chokepoint keeps its AP for the
    /// envelopment — it attacks only the unit on its chokepoint or the
    /// defender of the operation's breakthrough sector.
    #[serde(default)]
    pub pocket_first: bool,
    /// R-AI-01 «удержание взятого»: a garrison of an own objective of the
    /// attacking side stays while an enemy ground unit is within this many
    /// hexes: it neither moves off, nor advances out, nor leaves for an
    /// operation or a breakthrough (with `keep_objectives`; 0 = off, the
    /// garrison of `keep_objectives` alone holds within `move.defend_radius`).
    #[serde(default)]
    pub hold_radius: u32,
    /// R-AI-01 «удержание взятого»: a ground unit of the attacking side in
    /// contact with an enemy ground unit holds its hex and digs in (R-ENT:
    /// entrenchment grows only without movement) — unless an operation, a
    /// withdrawal, a guard or a siege sends it.
    #[serde(default)]
    pub hold_contact: bool,
    /// R-AI-01 «котлы» (охват контактом): a free unit of the attacking side
    /// heads for the nearest enemy ground unit or objective it can take now,
    /// not for the sequence's objective — the line closes on every enemy
    /// unit and its ZOC cuts the enemy's supply paths.
    #[serde(default)]
    pub close_contact: bool,
    /// The attacking side of `keep_objectives` and `attacker_*`: a side with
    /// a `sequence` in the hints and `attacker: true` there; without the
    /// flag (the scenarios of 1967), whose hint aggressiveness (before the
    /// per-game spread) is at least this; 0 = every side with a sequence.
    #[serde(default)]
    pub attacker_from: f64,
    /// «Наступающая сторона» of `min_exchange`, `attacker_pocket_discount`,
    /// `pocket_first`, `hold_radius`, `hold_contact`, `close_contact`: an
    /// attacking side whose hints say `offensive` (else `attacker`); without
    /// the flags, whose hint aggressiveness is at least this (0 — every
    /// attacking side).
    #[serde(default)]
    pub offensive_from: f64,
    /// R-AI-01, R-AIR-02/03 «авиаудар по ожидаемой ценности» (designer
    /// decision 2026-12-02): a sortie flies only when its expected value is
    /// positive — the target's losses in MPP (weighed by `attack.nm_weight`,
    /// after the steps the striker loses before the strike) and the
    /// interceptors' losses, minus the own losses in MPP (interception, SAM
    /// umbrella, return fire, escorts) and minus the price of the readiness
    /// it costs (`air_fatigue_weight`); breakthrough sorties too; the
    /// objective bonus only ranks the sorties that pass. Off — v1.
    #[serde(default)]
    pub air_value: bool,
    /// The price of a sortie's readiness (R-AIR-01): the share of its gain
    /// the next sortie loses — the readiness the aircraft lacks at its next
    /// own day phase if it flies now, against resting, over the readiness it
    /// would have then — × this.
    #[serde(default)]
    pub air_fatigue_weight: f64,
    /// R-TECH-02, R-AI-01 п. 3 «ускорения»: the economy values a tech boost
    /// by the change of the side's sorties too (the value of `air_value`),
    /// over the own day phases after it is ready, in VP at the rate of the
    /// phase's best reinforcement or purchase. Off — only ground attacks (v1).
    #[serde(default)]
    pub air_boosts: bool,
    /// R-AI-01, R-NM-02 «удары по гарнизонам целей» (designer decision
    /// 2026-12-05): a ground sortie (`air_value`) also gains the change of
    /// the expected VP of the objectives within `air_objective_radius` of
    /// the target — each objective's margin × the side's chance to hold it,
    /// own power over own and enemy power within that radius (as the attack
    /// target's expected VP), before and after the target loses its
    /// expected steps — in MPP at the price of the striker's step over the
    /// VP the side loses per step (R-NM-01), × this. 0 — off.
    #[serde(default)]
    pub air_objective_weight: f64,
    /// The radius of `air_objective_weight`: the objectives this close to the
    /// target and the power this close to them, hexes.
    #[serde(default)]
    pub air_objective_radius: u32,
    /// The objectives of `air_objective_weight` are those this close to the
    /// target (its garrison and the units next to it with 1); 0 — within
    /// `air_objective_radius`.
    #[serde(default)]
    pub air_objective_reach: u32,
    /// R-ENG-01, R-AI-01 «Укрепить» (designer decision 2026-12-05, Б): a
    /// unit allowed to fortify does so in its hex when the gain beats the
    /// price of its phase. Gain — over the side's own objectives (and own
    /// chokepoints of the plan, by their VP) within `fortify_radius` of the
    /// hex with an enemy ground unit within that radius of them: the margin
    /// × the change of the side's chance to hold it (own power over own and
    /// enemy power) as the hex's holder gains the defence of the extra
    /// entrenchment it reaches by the end (+2 to the cap, growing as usual
    /// over the own phases left), in MPP at the unit's step price over the
    /// VP the side loses per step (R-NM-01), × this. 0 — off (v1).
    #[serde(default)]
    pub fortify_weight: f64,
    /// The radius of `fortify_weight`, hexes (objectives near the hex and
    /// the power near them).
    #[serde(default)]
    pub fortify_radius: u32,
    /// The price of the unit's phase (it loses its AP and strikes), as a
    /// share of the unit's MPP (strength × step price).
    #[serde(default)]
    pub fortify_phase_cost: f64,
    /// R-AIR-05, R-AI-01 «удар по источнику»: a source strike gains the
    /// readiness the owner's ground units lose by the lower supply (R-UNIT-01:
    /// `per_supply` × the drop × morale, × strength × step price) over its
    /// phases until the source recovers (R-SUP-01, +1 a phase), × this —
    /// the share of a step's MPP one phase of its readiness is worth. With
    /// `source_income_weight` 0 too — off (v1).
    #[serde(default)]
    pub source_supply_weight: f64,
    /// R-AIR-05, R-ECO-01: the owner's income lost by the lower supply over
    /// the same phases, × this (MPP of the enemy against own MPP).
    #[serde(default)]
    pub source_income_weight: f64,
    /// R-MOVE-02, R-AI-01 «переправа v2» (designer decisions 2026-12-05):
    /// the canal edge for a bridge is chosen by its value — the flow of own
    /// ground units on the near bank within this many hexes of the near hex
    /// (power / (1 + their way through the bridge to the nearest objective
    /// not held beyond it)), counting only the units no other own crossing
    /// serves unless that crossing may be lost (its loss chance), × the
    /// chance the new bridge survives (enemy artillery in range, enemy
    /// strike aircraft), × `crossing_zoc_factor` in enemy ZOC, discounted
    /// for the builder's way to the bank. The roller bridge (R-MOVE-02) is
    /// driven and deployed by the same value. 0 — off (v1: the nearest edge
    /// to the objective, the roller moves as any unit).
    #[serde(default)]
    pub crossing_flow_radius: u32,
    /// An existing (or planned) crossing serves a unit when its way through
    /// it is at most this many hexes longer than through the new edge.
    #[serde(default)]
    pub crossing_detour: u32,
    /// The value multiplier of an edge whose near or far hex is in the ZOC
    /// of an enemy ground unit (the bridge and its bridgehead under fire).
    #[serde(default)]
    pub crossing_zoc_factor: f64,
    /// The share of an enemy strike aircraft's sorties expected against a
    /// bridge (× `bridge.air_strike_destroy_chance`).
    #[serde(default)]
    pub crossing_air_threat: f64,
    /// The share of `crossing_air_threat` left over a bank under an own SAM
    /// umbrella.
    #[serde(default)]
    pub crossing_umbrella_air: f64,
    /// The discount per hex of the builder's way to the near bank (+1 when
    /// the far bank needs a boat crossing first): value / (1 + this × way).
    #[serde(default)]
    pub crossing_delay_weight: f64,
    /// «Переправа нужна»: an engineer bridges only if the edge's value with
    /// the other crossings is at least this share of its value without them
    /// (1 with no other crossing; with a safe crossing serving the same units
    /// near 0). Otherwise it is free for «сапёр». The roller bridge has no
    /// other use: any value above 0.
    #[serde(default)]
    pub crossing_backup_share: f64,
    /// R-ENG-01 «сапёр»: an engineer with no crossing to make goes to the
    /// own hex within this many hexes where «Укрепить» is worth most
    /// (`fortify_weight`) and fortifies it the next phase; 0 — off.
    #[serde(default)]
    pub sapper_radius: u32,
    /// «Плацдарм»: an own bridgehead hex (the far end of a built bridge, off
    /// the side's home bank) counts for «Укрепить» as a hex worth this many
    /// VP (as the plan's own chokepoints); 0 — not counted.
    #[serde(default)]
    pub sapper_bridgehead_vp: f64,
}

/// The players of `ai.json` (R-AI-01): `v1` — the file as is; `v2` — its
/// section `players.v2` laid over it (objects merged key by key, other
/// values replaced). One file, one policy engine: v2 differs from v1 only by
/// weights and by behaviours switched on in its section.
pub const PLAYERS: [&str; 2] = ["v1", "v2"];

/// `ai.json` of `player` as a JSON value (for per-side overrides on top).
pub fn player_json(json: &str, player: &str) -> Result<serde_json::Value, String> {
    let mut v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("ai.json: {e}"))?;
    let overlay = v
        .as_object_mut()
        .and_then(|o| o.remove("players"))
        .unwrap_or(serde_json::Value::Null);
    match player {
        "v1" => {}
        "v2" => {
            let over = overlay
                .get(player)
                .ok_or_else(|| format!("ai.json: no players.{player}"))?;
            merge(&mut v, over);
        }
        _ => return Err(format!("unknown AI player `{player}` (v1 | v2)")),
    }
    Ok(v)
}

/// Lays `over` on `base`: objects key by key, anything else replaced.
fn merge(base: &mut serde_json::Value, over: &serde_json::Value) {
    match (base, over) {
        (serde_json::Value::Object(b), serde_json::Value::Object(o)) => {
            for (k, v) in o {
                if k == "_comment" {
                    continue;
                }
                match b.get_mut(k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

impl AiParams {
    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("ai.json: {e}"))
    }

    /// The weights of AI player `player` (`v1`, `v2`) from `ai.json`.
    pub fn for_player(json: &str, player: &str) -> Result<Self, String> {
        let v = player_json(json, player)?;
        serde_json::from_value(v).map_err(|e| format!("ai.json ({player}): {e}"))
    }
}

#[derive(Debug, Deserialize)]
struct PriorityFile {
    hex: [i32; 2],
    weight: f64,
}

#[derive(Debug, Deserialize)]
struct SideHintFile {
    side: u8,
    #[serde(default)]
    aggressiveness: Option<f64>,
    #[serde(default)]
    priorities: Vec<PriorityFile>,
    /// Objectives in the order the side takes them (operation «следующая цель»).
    #[serde(default)]
    sequence: Vec<[i32; 2]>,
    /// A defending side's free units go to the nearest threatened own objective.
    #[serde(default)]
    idle_to_objectives: bool,
    /// R-AI-01 п. 4: before this turn, ground units under the side's own SAM
    /// umbrellas do not leave them.
    #[serde(default)]
    umbrella_hold_until: Option<u32>,
    /// R-AI-01 «наступающая сторона» (designer decision 2026-12-02, variant
    /// (в)): the scenario says whether the side attacks.
    #[serde(default)]
    attacker: Option<bool>,
    /// The offensive weights of v2 for an attacking side; without it they
    /// follow `attacker`.
    #[serde(default)]
    offensive: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct SectorFile {
    id: String,
    hexes: Vec<[i32; 2]>,
}

#[derive(Debug, Deserialize)]
struct HintsFile {
    #[serde(default, rename = "_comment")]
    _comment: Option<String>,
    #[serde(default)]
    sides: Vec<SideHintFile>,
    #[serde(default)]
    sectors: Vec<SectorFile>,
}

/// One side's hints: how readily it attacks and which hexes matter most.
#[derive(Debug, Clone, Default)]
pub struct SideHints {
    pub aggressiveness: Option<f64>,
    /// Extra weight of a hex as a goal (objectives default to their VP).
    pub priorities: BTreeMap<Hex, f64>,
    /// R-AI-01 operation «следующая цель»: objectives in order; the attack
    /// goes to the first one the side does not hold, then on to the next.
    pub sequence: Vec<Hex>,
    /// R-AI-01 hint (designer decision 2026-11-27): when the side does not
    /// attack, its free units go to the nearest own objective the enemy is
    /// closing in on (within twice the defence radius) instead of holding.
    pub idle_to_objectives: bool,
    /// R-AI-01 п. 4 «не выходить из-под зонтика ПВО до хода N»: before turn
    /// N the side's ground units standing under its own SAM umbrellas
    /// (R-AIR-03) end no move outside them. `None` — no hold.
    pub umbrella_hold_until: Option<u32>,
    /// R-AI-01 «наступающая сторона» (designer decision 2026-12-02, variant
    /// (в)): `Some(true)` — the side attacks (`keep_objectives`,
    /// `attacker_*` of v2, given a `sequence`), `Some(false)` — it does not;
    /// `None` — hint aggressiveness against `v2.attacker_from`.
    pub attacker: Option<bool>,
    /// The offensive weights of v2 (`min_exchange`, pockets, contact, hold)
    /// for an attacking side: `None` — as `attacker` when it is given, else
    /// hint aggressiveness against `v2.offensive_from`. `Some(false)` with
    /// `attacker: true` — an attacker that keeps the v2 of 1967 (Egypt on
    /// «Переправа», holding under its umbrellas).
    pub offensive: Option<bool>,
}

/// `scenario.json` → `ai` (R-AI-01 «подсказки сценария»).
#[derive(Debug, Clone, Default)]
pub struct AiHints {
    pub sides: BTreeMap<SideId, SideHints>,
    /// R-AI-01 «сектора»: (id, hexes) — threat and forces are counted by sector.
    pub sectors: Vec<(String, Vec<Hex>)>,
}

impl AiHints {
    /// Hints from the scenario text; a scenario without `ai` has none.
    pub fn from_scenario_json(json: &str) -> Result<Self, String> {
        let v: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("scenario.json: {e}"))?;
        let Some(ai) = v.get("ai") else {
            return Ok(Self::default());
        };
        let file: HintsFile =
            serde_json::from_value(ai.clone()).map_err(|e| format!("scenario.json ai: {e}"))?;
        let sides = file
            .sides
            .into_iter()
            .map(|s| {
                let hints = SideHints {
                    aggressiveness: s.aggressiveness,
                    priorities: s
                        .priorities
                        .into_iter()
                        .map(|p| (offset_to_axial(p.hex), p.weight))
                        .collect(),
                    sequence: s.sequence.into_iter().map(offset_to_axial).collect(),
                    idle_to_objectives: s.idle_to_objectives,
                    umbrella_hold_until: s.umbrella_hold_until,
                    attacker: s.attacker,
                    offensive: s.offensive,
                };
                (SideId(s.side), hints)
            })
            .collect();
        let sectors = file
            .sectors
            .into_iter()
            .map(|s| (s.id, s.hexes.into_iter().map(offset_to_axial).collect()))
            .collect();
        Ok(Self { sides, sectors })
    }

    pub fn aggressiveness(&self, side: SideId, default: f64) -> f64 {
        self.sides
            .get(&side)
            .and_then(|s| s.aggressiveness)
            .unwrap_or(default)
            .clamp(0.0, 1.0)
    }
}
