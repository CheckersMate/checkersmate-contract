use soroban_sdk::{Address, Env};

use crate::errors::Error;
use crate::types::{Config, DataKey, Match, PlayerStats};

// Roughly 17,280 ledgers close per day. Persistent entries are topped
// up to about 60 days whenever they fall below about 30 days, so a
// live match or a player record cannot expire mid-game.
const TTL_THRESHOLD: u32 = 30 * 17_280;
const TTL_EXTEND_TO: u32 = 60 * 17_280;

fn extend_persistent(env: &Env, key: &DataKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn extend_instance(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

pub fn has_config(env: &Env) -> bool {
    env.storage().instance().has(&DataKey::Config)
}

pub fn get_config(env: &Env) -> Result<Config, Error> {
    let config = env
        .storage()
        .instance()
        .get(&DataKey::Config)
        .ok_or(Error::NotInitialized)?;
    extend_instance(env);
    Ok(config)
}

pub fn set_config(env: &Env, config: &Config) {
    env.storage().instance().set(&DataKey::Config, config);
    extend_instance(env);
}

pub fn get_next_match_id(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&DataKey::NextMatchId)
        .unwrap_or(1)
}

pub fn set_next_match_id(env: &Env, id: u64) {
    env.storage().instance().set(&DataKey::NextMatchId, &id);
    extend_instance(env);
}

pub fn get_match(env: &Env, id: u64) -> Result<Match, Error> {
    let key = DataKey::Match(id);
    let game = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::MatchNotFound)?;
    extend_persistent(env, &key);
    Ok(game)
}

pub fn set_match(env: &Env, game: &Match) {
    let key = DataKey::Match(game.id);
    env.storage().persistent().set(&key, game);
    extend_persistent(env, &key);
}

pub fn get_player(env: &Env, player: &Address) -> Option<PlayerStats> {
    let key = DataKey::Player(player.clone());
    let stats = env.storage().persistent().get(&key)?;
    extend_persistent(env, &key);
    Some(stats)
}

pub fn set_player(env: &Env, player: &Address, stats: &PlayerStats) {
    let key = DataKey::Player(player.clone());
    env.storage().persistent().set(&key, stats);
    extend_persistent(env, &key);
}

/// Stored stats, or a fresh record at the default rating. Does not
/// write; settlement persists the record when a match finishes.
pub fn player_or_default(env: &Env, config: &Config, player: &Address) -> PlayerStats {
    get_player(env, player).unwrap_or(PlayerStats {
        rating: config.default_rating,
        wins: 0,
        losses: 0,
        draws: 0,
        matches_played: 0,
    })
}
