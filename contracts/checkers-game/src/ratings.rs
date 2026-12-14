//! Integer-only ELO and rating-bracket stake caps. No floats
//! anywhere: expected scores come from a fixed basis-point table.

use crate::types::Config;

pub const RATING_FLOOR: u32 = 100;

/// Expected score in basis points (10000 = 1.0) for the
/// higher-rated player, by absolute rating gap.
fn expected_bp(gap: u32) -> i32 {
    match gap {
        0..=99 => 5000,
        100..=199 => 6400,
        200..=299 => 7600,
        300..=399 => 8500,
        _ => 9100,
    }
}

/// New rating after a result worth `actual_bp` (10000 win, 5000
/// draw, 0 loss) against `opponent`. Integer division truncates
/// toward zero; the result is floored at 100.
pub fn updated_rating(rating: u32, opponent: u32, actual_bp: i32, k_factor: u32) -> u32 {
    let gap = rating.abs_diff(opponent);
    let expected = if rating >= opponent {
        expected_bp(gap)
    } else {
        10_000 - expected_bp(gap)
    };
    let delta = k_factor as i32 * (actual_bp - expected) / 10_000;
    let updated = rating as i32 + delta;
    if updated < RATING_FLOOR as i32 {
        RATING_FLOOR
    } else {
        updated as u32
    }
}

/// Maximum stake for a rating bracket, as a fraction of `max_stake`:
/// 1000–1199 → 25%, 1200–1399 → 50%, 1400–1599 → 75%, 1600+ → 100%.
/// Ratings below 1000 use the lowest bracket.
pub fn stake_cap(config: &Config, rating: u32) -> i128 {
    let percent: i128 = match rating {
        0..=1199 => 25,
        1200..=1399 => 50,
        1400..=1599 => 75,
        _ => 100,
    };
    config.max_stake * percent / 100
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::{testutils::Address as _, Address, Env};

    #[test]
    fn equal_ratings_win_draw_loss() {
        assert_eq!(updated_rating(1000, 1000, 10_000, 32), 1016);
        assert_eq!(updated_rating(1000, 1000, 5_000, 32), 1000);
        assert_eq!(updated_rating(1000, 1000, 0, 32), 984);
    }

    #[test]
    fn every_band_higher_rated_wins_and_loses() {
        // Gap 99: still the 5000 band.
        assert_eq!(updated_rating(1099, 1000, 10_000, 32), 1115);
        // Gap 100: 6400 band. Win: 32*3600/10000 = 11 (truncated).
        assert_eq!(updated_rating(1100, 1000, 10_000, 32), 1111);
        // Loss: 32*(-6400)/10000 = -20 (truncated toward zero).
        assert_eq!(updated_rating(1100, 1000, 0, 32), 1080);
        // Gap 200: 7600 band.
        assert_eq!(updated_rating(1200, 1000, 10_000, 32), 1207);
        assert_eq!(updated_rating(1200, 1000, 0, 32), 1176);
        // Gap 300: 8500 band.
        assert_eq!(updated_rating(1300, 1000, 10_000, 32), 1304);
        assert_eq!(updated_rating(1300, 1000, 0, 32), 1273);
        // Gap 400 and beyond: 9100 band, clamped.
        assert_eq!(updated_rating(1400, 1000, 10_000, 32), 1402);
        assert_eq!(updated_rating(2000, 1000, 10_000, 32), 2002);
        assert_eq!(updated_rating(1400, 1000, 0, 32), 1371);
    }

    #[test]
    fn lower_rated_player_mirror() {
        // Upset win at gap 400: expected 900, delta 32*9100/10000=29.
        assert_eq!(updated_rating(1000, 1400, 10_000, 32), 1029);
        // Expected loss at gap 400: delta 32*(-900)/10000 = -2.
        assert_eq!(updated_rating(1000, 1400, 0, 32), 998);
        // Draw as underdog gains: 32*(5000-900)/10000 = 13.
        assert_eq!(updated_rating(1000, 1400, 5_000, 32), 1013);
        // Draw as favourite loses the mirror amount.
        assert_eq!(updated_rating(1400, 1000, 5_000, 32), 1387);
    }

    #[test]
    fn rating_floor() {
        assert_eq!(updated_rating(110, 110, 0, 32), 100);
        assert_eq!(updated_rating(100, 100, 0, 32), 100);
        assert_eq!(updated_rating(101, 500, 0, 32), 100);
    }

    #[test]
    fn bracket_caps() {
        let env = Env::default();
        let config = Config {
            admin: Address::generate(&env),
            usdc: Address::generate(&env),
            min_stake: 10_000_000,
            max_stake: 100_000_000,
            k_factor: 32,
            default_rating: 1000,
        };
        assert_eq!(stake_cap(&config, 100), 25_000_000);
        assert_eq!(stake_cap(&config, 1000), 25_000_000);
        assert_eq!(stake_cap(&config, 1199), 25_000_000);
        assert_eq!(stake_cap(&config, 1200), 50_000_000);
        assert_eq!(stake_cap(&config, 1399), 50_000_000);
        assert_eq!(stake_cap(&config, 1400), 75_000_000);
        assert_eq!(stake_cap(&config, 1599), 75_000_000);
        assert_eq!(stake_cap(&config, 1600), 100_000_000);
        assert_eq!(stake_cap(&config, 2400), 100_000_000);
    }
}
