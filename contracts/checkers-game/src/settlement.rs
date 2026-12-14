//! Settlement: the one path every finish goes through (win by
//! move, resign, timeout, draw). Payout, ratings, stats, status
//! and events happen together; there is no separate payout or
//! rating function.

use soroban_sdk::{token, Address, Env, Symbol};

use crate::ratings;
use crate::storage;
use crate::types::{Config, Match, MatchStatus};

/// The one settlement path for every finish: payout, ratings,
/// stats, status, events. `winner` is None for a draw.
#[allow(deprecated)] // events use the spec's topic/data format
pub(crate) fn settle(
    env: &Env,
    config: &Config,
    game: &mut Match,
    winner: Option<Address>,
    reason: Symbol,
) {
    let light = game.player_light.clone();
    let dark = match &game.player_dark {
        Some(dark) => dark.clone(),
        None => return,
    };
    let pot = game.stake * 2;
    let token = token::Client::new(env, &config.usdc);
    let contract = env.current_contract_address();
    let (light_actual, dark_actual) = match &winner {
        Some(w) if *w == light => {
            token.transfer(&contract, &light, &pot);
            (10_000, 0)
        }
        Some(_) => {
            token.transfer(&contract, &dark, &pot);
            (0, 10_000)
        }
        None => {
            // Split the pot; an odd stroop goes to light.
            token.transfer(&contract, &dark, &(pot / 2));
            token.transfer(&contract, &light, &(pot - pot / 2));
            (5_000, 5_000)
        }
    };

    let mut light_stats = storage::player_or_default(env, config, &light);
    let mut dark_stats = storage::player_or_default(env, config, &dark);
    let light_old = light_stats.rating;
    let dark_old = dark_stats.rating;
    light_stats.rating =
        ratings::updated_rating(light_old, dark_old, light_actual, config.k_factor);
    dark_stats.rating = ratings::updated_rating(dark_old, light_old, dark_actual, config.k_factor);
    light_stats.matches_played += 1;
    dark_stats.matches_played += 1;
    match &winner {
        Some(w) if *w == light => {
            light_stats.wins += 1;
            dark_stats.losses += 1;
        }
        Some(_) => {
            dark_stats.wins += 1;
            light_stats.losses += 1;
        }
        None => {
            light_stats.draws += 1;
            dark_stats.draws += 1;
        }
    }
    storage::set_player(env, &light, &light_stats);
    storage::set_player(env, &dark, &dark_stats);

    game.status = MatchStatus::Finished;
    game.winner = winner.clone();
    env.events().publish(
        (Symbol::new(env, "match_finished"),),
        (game.id, winner, reason),
    );
    env.events().publish(
        (Symbol::new(env, "rating_updated"),),
        (light, light_old, light_stats.rating),
    );
    env.events().publish(
        (Symbol::new(env, "rating_updated"),),
        (dark, dark_old, dark_stats.rating),
    );
}
