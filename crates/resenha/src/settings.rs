use serde::{Deserialize, Serialize};

/// Points are represented as integer millionths in the persisted match.
pub const SCORE_SCALE: i64 = 1_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub rounds: u32,
    pub short_seconds: u32,
    pub long_seconds: u32,
    pub vote_seconds: u32,
    pub special_seconds: u32,
    pub reveal_seconds: u32,
    pub max_chars: u32,
    pub special_percent: u32,
    pub special_multiplier: f64,
    pub points_per_vote: f64,
    pub preference_weight: f64,
    pub bonus_threshold: u32,
    pub preference_bonus: f64,
    pub bonus_min_eligible: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rounds: 10,
            short_seconds: 60,
            long_seconds: 80,
            vote_seconds: 50,
            special_seconds: 60,
            reveal_seconds: 5,
            max_chars: 300,
            special_percent: 25,
            special_multiplier: 1.2,
            points_per_vote: 1.0,
            preference_weight: 1.0,
            bonus_threshold: 75,
            preference_bonus: 1.0,
            bonus_min_eligible: 3,
        }
    }
}

impl Settings {
    pub fn is_valid(&self) -> bool {
        (5..=50).contains(&self.rounds)
            && (15..=180).contains(&self.short_seconds)
            && (15..=240).contains(&self.long_seconds)
            && self.long_seconds >= self.short_seconds
            && (15..=120).contains(&self.vote_seconds)
            && (15..=180).contains(&self.special_seconds)
            && (3..=30).contains(&self.reveal_seconds)
            && (50..=500).contains(&self.max_chars)
            && self.special_percent <= 50
            && decimal_in(self.special_multiplier, 1.0, 2.0)
            && decimal_in(self.points_per_vote, 0.1, 10.0)
            && decimal_in(self.preference_weight, 0.0, 5.0)
            && (50..=100).contains(&self.bonus_threshold)
            && decimal_in(self.preference_bonus, 0.0, 10.0)
            && (1..=14).contains(&self.bonus_min_eligible)
    }

    pub fn special_count(&self, players: usize) -> u32 {
        if players < 4 || self.special_percent == 0 {
            0
        } else {
            (self.rounds * self.special_percent / 100)
                .max(1)
                .min(self.rounds)
        }
    }

    pub fn max_duration_seconds(&self, players: usize) -> u32 {
        let special = self.special_count(players);
        (self.rounds - special) * (self.long_seconds + self.vote_seconds + self.reveal_seconds)
            + special * (2 * self.special_seconds + self.vote_seconds + self.reveal_seconds)
    }
}

// Limit configuration precision to the precision the scorer can represent.
fn decimal_in(value: f64, min: f64, max: f64) -> bool {
    let scaled = value * SCORE_SCALE as f64;
    (min..=max).contains(&value) && (scaled - scaled.round()).abs() < 1e-6
}
