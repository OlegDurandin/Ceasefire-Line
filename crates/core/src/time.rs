//! R-TURN-02, R-SCALE-01 (decision 2026-12-01, `company_scale`): the length
//! of a turn and the time of day of every turn. One function —
//! [`TurnClock::at`] — answers «what time is it on turn N» for the rules, the
//! AI, the WASM bridge and the client; nobody else counts turns per day.
//!
//! Defaults live in `rules.json` `time` (a 12-hour turn starting 06:00, night
//! from 18:00 to 06:00: odd turns are day, even turns are night); a scenario
//! may override any field (`scenario.json` `time`).

use serde::{Deserialize, Serialize};

use crate::error::RuleError;

const HOURS_PER_DAY: u32 = 24;

/// `rules.json` `time`: the defaults of every scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeRules {
    /// Hours of one turn (both phases); divides 24.
    pub turn_hours: u32,
    /// Hour (0–23) at which turn 1 begins.
    pub first_turn_hour: u32,
    /// A turn is night when it begins at or after this hour …
    pub night_start_hour: u32,
    /// … or before this one (the window may wrap past midnight).
    pub night_end_hour: u32,
}

/// `scenario.json` `time`: any field overrides the default of `rules.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeSetup {
    #[serde(default)]
    pub turn_hours: Option<u32>,
    #[serde(default)]
    pub first_turn_hour: Option<u32>,
    #[serde(default)]
    pub night_start_hour: Option<u32>,
    #[serde(default)]
    pub night_end_hour: Option<u32>,
}

/// The time of day of one turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnTime {
    /// Whole days since the day of the scenario's first turn (its date).
    pub day: u32,
    /// Hour (0–23) at which the turn begins.
    pub hour: u32,
    /// R-TURN-02: night penalties apply, aircraft do not fly.
    pub night: bool,
}

/// The scenario's clock: rules defaults with the scenario's overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnClock {
    pub turn_hours: u32,
    pub first_turn_hour: u32,
    pub night_start_hour: u32,
    pub night_end_hour: u32,
    /// The scenario's first turn: day 0 of the calendar.
    pub start_turn: u32,
}

impl TimeRules {
    pub fn validate(&self) -> Result<(), RuleError> {
        TurnClock::new(self, &TimeSetup::default(), 1).map(|_| ())
    }
}

impl TurnClock {
    pub fn new(rules: &TimeRules, setup: &TimeSetup, start_turn: u32) -> Result<Self, RuleError> {
        let clock = Self {
            turn_hours: setup.turn_hours.unwrap_or(rules.turn_hours),
            first_turn_hour: setup.first_turn_hour.unwrap_or(rules.first_turn_hour),
            night_start_hour: setup.night_start_hour.unwrap_or(rules.night_start_hour),
            night_end_hour: setup.night_end_hour.unwrap_or(rules.night_end_hour),
            start_turn,
        };
        let bad = |m: &str| Err(RuleError::InvalidData(format!("time: {m}")));
        if clock.turn_hours == 0 || !HOURS_PER_DAY.is_multiple_of(clock.turn_hours) {
            return bad("turn_hours must divide 24");
        }
        let hours = [
            clock.first_turn_hour,
            clock.night_start_hour,
            clock.night_end_hour,
        ];
        if hours.iter().any(|h| *h >= HOURS_PER_DAY) {
            return bad("hours must be 0–23");
        }
        if start_turn == 0 {
            return bad("start_turn must be >= 1");
        }
        Ok(clock)
    }

    /// Turns in one day (2 for 12-hour turns, 4 for 6-hour turns).
    pub fn turns_per_day(&self) -> u32 {
        HOURS_PER_DAY / self.turn_hours
    }

    /// Hours from midnight of turn 1's day to the start of `turn`.
    fn hours_since(&self, turn: u32) -> u64 {
        u64::from(self.first_turn_hour)
            + u64::from(turn.saturating_sub(1)) * u64::from(self.turn_hours)
    }

    /// R-TURN-02: the day, hour and day/night of `turn`.
    pub fn at(&self, turn: u32) -> TurnTime {
        let day = |t| self.hours_since(t) / u64::from(HOURS_PER_DAY);
        let hour = (self.hours_since(turn) % u64::from(HOURS_PER_DAY)) as u32;
        let (from, to) = (self.night_start_hour, self.night_end_hour);
        let night = if from <= to {
            from <= hour && hour < to
        } else {
            hour >= from || hour < to
        };
        TurnTime {
            day: u32::try_from(day(turn).saturating_sub(day(self.start_turn))).unwrap_or(u32::MAX),
            hour,
            night,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> TimeRules {
        TimeRules {
            turn_hours: 12,
            first_turn_hour: 6,
            night_start_hour: 18,
            night_end_hour: 6,
        }
    }

    #[test]
    fn r_turn_02_twelve_hours_odd_day_even_night() {
        let c = TurnClock::new(&rules(), &TimeSetup::default(), 1).unwrap();
        assert_eq!(c.turns_per_day(), 2);
        for turn in 1..=40 {
            let t = c.at(turn);
            assert_eq!(t.night, turn % 2 == 0, "turn {turn}");
            assert_eq!(t.day, (turn - 1) / 2, "turn {turn}");
        }
    }

    #[test]
    fn r_turn_02_day_counts_from_the_start_turn() {
        let c = TurnClock::new(&rules(), &TimeSetup::default(), 3).unwrap();
        assert_eq!(c.at(3).day, 0);
        assert_eq!(c.at(5).day, 1);
    }

    #[test]
    fn r_turn_02_six_hours_four_turns_a_day_one_night() {
        let setup = TimeSetup {
            turn_hours: Some(6),
            first_turn_hour: Some(4),
            night_start_hour: Some(22),
            night_end_hour: Some(4),
        };
        let c = TurnClock::new(&rules(), &setup, 1).unwrap();
        assert_eq!(c.turns_per_day(), 4);
        let got: Vec<(u32, u32, bool)> = (1..=8)
            .map(|t| c.at(t))
            .map(|t| (t.day, t.hour, t.night))
            .collect();
        assert_eq!(
            got,
            [
                (0, 4, false),
                (0, 10, false),
                (0, 16, false),
                (0, 22, true),
                (1, 4, false),
                (1, 10, false),
                (1, 16, false),
                (1, 22, true),
            ]
        );
    }

    #[test]
    fn r_turn_02_bad_clock_refused() {
        let bad = |s: TimeSetup| TurnClock::new(&rules(), &s, 1).is_err();
        assert!(bad(TimeSetup {
            turn_hours: Some(5),
            ..TimeSetup::default()
        }));
        assert!(bad(TimeSetup {
            turn_hours: Some(0),
            ..TimeSetup::default()
        }));
        assert!(bad(TimeSetup {
            first_turn_hour: Some(24),
            ..TimeSetup::default()
        }));
    }
}
