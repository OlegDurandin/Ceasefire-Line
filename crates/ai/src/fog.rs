//! R-MODE-01: the only gate from live state to a faction's planning board.

use std::{borrow::Cow, collections::BTreeMap};

use ceasefire_core::{
    game::{Command, GameState, UnitId, Visibility},
    side::SideId,
};
use serde::Deserialize;

pub(crate) fn order_unit(command: &Command) -> Option<UnitId> {
    match command {
        Command::Move { unit, .. }
        | Command::Attack { unit, .. }
        | Command::Bombard { unit, .. }
        | Command::Advance { unit }
        | Command::Reinforce { unit, .. }
        | Command::Transfer { unit, .. }
        | Command::PinToHq { unit, .. }
        | Command::Fortify { unit }
        | Command::BuildBridge { unit, .. }
        | Command::BombardBridge { unit, .. }
        | Command::DeclareAttack { unit, .. }
        | Command::AirStrike { unit, .. }
        | Command::HeliTransfer { unit, .. }
        | Command::AirStrikeSource { unit, .. }
        | Command::AirStrikeAirfield { unit, .. }
        | Command::AirStrikeBridge { unit, .. }
        | Command::Rebase { unit, .. }
        | Command::AirGround { unit, .. }
        | Command::NavalMove { unit, .. }
        | Command::NavalBombard { unit, .. }
        | Command::NavalEmbark { unit, .. }
        | Command::NavalLand { unit, .. } => Some(*unit),
        Command::Purchase { .. }
        | Command::BuyTechBoost { .. }
        | Command::ResolveCombat { .. }
        | Command::TakeDecision { .. }
        | Command::EndPhase => None,
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FogWeights {
    pub ghost_max_age_turns: u8,
    /// Priors calibrated offline, by enemy side slot and class.
    pub class_strength: BTreeMap<u8, BTreeMap<String, u8>>,
    pub default_strength: Option<u8>,
    /// An observed empty hex may end a move even at the edge of observation.
    #[serde(default)]
    pub frontier_move: bool,
    /// Estimated ground steps that warrant keeping an objective garrison on defense.
    #[serde(default)]
    pub garrison_min_steps: u32,
}

#[derive(Debug)]
pub struct FogAssumption {
    pub contact: UnitId,
    pub side: SideId,
    pub class: String,
    pub strength: u8,
    pub remembered: bool,
}

pub(crate) struct PlanningView<'a> {
    pub state: Cow<'a, GameState>,
    visibility: Option<Visibility>,
    frontier_move: bool,
}

impl<'a> PlanningView<'a> {
    pub fn new(
        state: &'a GameState,
        weights: &FogWeights,
        mut trace: Option<&mut Vec<FogAssumption>>,
    ) -> Self {
        if let Some(log) = trace.as_mut() {
            log.clear();
        }
        if !state.variants().fog {
            return Self {
                state: Cow::Borrowed(state),
                visibility: None,
                frontier_move: false,
            };
        }
        let observation = state.observation(state.active_side());
        let max_strength = state.data().rules.unit.max_strength;
        let ttl = u32::from(weights.ghost_max_age_turns);
        let guess = state.planning_estimate(&observation, |contact, remembered| {
            let age = state.turn().saturating_sub(contact.seen_turn);
            if remembered && age > ttl {
                return None;
            }
            let prior = || {
                weights
                    .class_strength
                    .get(&contact.side.0)
                    .and_then(|classes| classes.get(&contact.class).copied())
                    .or(weights.default_strength)
                    .unwrap_or_else(|| max_strength.div_ceil(2))
            };
            let strength = contact
                .strength
                .unwrap_or_else(prior)
                .clamp(1, max_strength);
            let strength = if remembered {
                ((u32::from(strength) * (ttl + 1 - age) + ttl.div_ceil(2)) / (ttl + 1)).max(1) as u8
            } else {
                strength
            };
            if contact.strength.is_none() {
                if let Some(log) = trace.as_mut() {
                    log.push(FogAssumption {
                        contact: contact.id,
                        side: contact.side,
                        class: contact.class.clone(),
                        strength,
                        remembered,
                    });
                }
            }
            Some(strength)
        });
        Self {
            state: Cow::Owned(guess),
            visibility: Some(observation.visibility),
            frontier_move: weights.frontier_move,
        }
    }

    /// R-MODE-01: stop ground movement at the edge of current knowledge and
    /// let the next decision see new contacts instead of assuming a clear route.
    pub fn finish(&self, mut command: Command) -> Option<Command> {
        if let (Some(view), Command::Move { path, .. }) = (&self.visibility, &mut command) {
            let prefix = path
                .iter()
                .take_while(|h| {
                    view.hexes.contains(h)
                        && h.neighbors()
                            .iter()
                            .all(|n| self.state.map().cell(*n).is_none() || view.hexes.contains(n))
                })
                .count();
            let end = if self.frontier_move {
                let limit =
                    prefix + usize::from(path.get(prefix).is_some_and(|h| view.hexes.contains(h)));
                path[..limit]
                    .iter()
                    .rposition(|h| self.state.unit_at(*h).is_none())
                    .map_or(0, |i| i + 1)
            } else {
                prefix.max(1)
            };
            if end == 0 {
                return None;
            }
            path.truncate(end);
        }
        Some(command)
    }
}
