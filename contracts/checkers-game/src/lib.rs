#![no_std]

mod errors;
mod rules;
mod storage;
#[cfg(test)]
mod test;
mod types;

use soroban_sdk::{contract, contractimpl, token, Address, Bytes, Env, Symbol, Vec};

use crate::errors::Error;
use crate::types::{Config, Match, MatchStatus, Variant};

const DEFAULT_RATING: u32 = 1000;
const MIN_SECONDS_PER_MOVE: u64 = 60;
const MAX_SECONDS_PER_MOVE: u64 = 604_800;

#[contract]
pub struct CheckersGame;

#[contractimpl]
impl CheckersGame {
    /// One-time setup. The admin must authorize, so nobody can
    /// front-run deployment and point the contract at a fake token.
    pub fn initialize(
        env: Env,
        admin: Address,
        usdc: Address,
        min_stake: i128,
        max_stake: i128,
        k_factor: u32,
    ) -> Result<(), Error> {
        admin.require_auth();
        if storage::has_config(&env) {
            return Err(Error::AlreadyInitialized);
        }
        if min_stake <= 0 || max_stake < min_stake {
            return Err(Error::StakeOutOfRange);
        }
        storage::set_config(
            &env,
            &Config {
                admin,
                usdc,
                min_stake,
                max_stake,
                k_factor,
                default_rating: DEFAULT_RATING,
            },
        );
        storage::set_next_match_id(&env, 1);
        Ok(())
    }

    /// Post a challenge. The creator is light and their stake is
    /// pulled into escrow in this same invocation.
    pub fn create_match(
        env: Env,
        creator: Address,
        opponent: Option<Address>,
        stake: i128,
        seconds_per_move: u64,
        variant: Variant,
    ) -> Result<u64, Error> {
        creator.require_auth();
        let config = storage::get_config(&env)?;
        if !(MIN_SECONDS_PER_MOVE..=MAX_SECONDS_PER_MOVE).contains(&seconds_per_move) {
            return Err(Error::InvalidTimeControl);
        }
        let creator_rating = storage::player_or_default(&env, &config, &creator).rating;
        validate_stake(&config, stake, creator_rating)?;

        token::Client::new(&env, &config.usdc).transfer(
            &creator,
            &env.current_contract_address(),
            &stake,
        );

        let id = storage::get_next_match_id(&env);
        storage::set_next_match_id(&env, id + 1);
        let game = Match {
            id,
            player_light: creator.clone(),
            player_dark: opponent.clone(),
            board: {
                let mut squares = [0u8; 100];
                let len = rules::initial_board(variant, &mut squares);
                Bytes::from_slice(&env, &squares[..len])
            },
            turn: creator.clone(),
            stake,
            status: MatchStatus::Open,
            winner: None,
            seconds_per_move,
            move_deadline: 0,
            move_count: 0,
            draw_offered_by: None,
            draw_offered_at_move: 0,
            variant,
        };
        storage::set_match(&env, &game);
        env.events().publish(
            (Symbol::new(&env, "match_created"),),
            (id, creator, opponent, stake, seconds_per_move),
        );
        Ok(id)
    }
    /// Accept an open or direct challenge. Pulls the matching stake
    /// and starts the clock for the first mover.
    pub fn accept_match(env: Env, acceptor: Address, match_id: u64) -> Result<(), Error> {
        acceptor.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Open {
            return Err(Error::MatchNotOpen);
        }
        if acceptor == game.player_light {
            return Err(Error::NotParticipant);
        }
        if let Some(invited) = &game.player_dark {
            if *invited != acceptor {
                return Err(Error::NotInvitedOpponent);
            }
        }
        let creator_rating = storage::player_or_default(&env, &config, &game.player_light).rating;
        let acceptor_rating = storage::player_or_default(&env, &config, &acceptor).rating;
        if creator_rating.abs_diff(acceptor_rating) > 400 {
            return Err(Error::RatingGapTooLarge);
        }
        validate_stake(&config, game.stake, acceptor_rating)?;

        token::Client::new(&env, &config.usdc).transfer(
            &acceptor,
            &env.current_contract_address(),
            &game.stake,
        );

        game.player_dark = Some(acceptor.clone());
        game.status = MatchStatus::Active;
        game.turn = match game.variant {
            Variant::English | Variant::Pool => acceptor.clone(),
            _ => game.player_light.clone(),
        };
        game.move_deadline = env.ledger().timestamp() + game.seconds_per_move;
        storage::set_match(&env, &game);
        env.events()
            .publish((Symbol::new(&env, "match_accepted"),), (match_id, acceptor));
        Ok(())
    }
    /// Cancel an open challenge and refund the creator's stake.
    pub fn cancel_match(env: Env, creator: Address, match_id: u64) -> Result<(), Error> {
        creator.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Open {
            return Err(Error::MatchNotOpen);
        }
        if creator != game.player_light {
            return Err(Error::NotParticipant);
        }
        token::Client::new(&env, &config.usdc).transfer(
            &env.current_contract_address(),
            &creator,
            &game.stake,
        );
        game.status = MatchStatus::Cancelled;
        storage::set_match(&env, &game);
        env.events()
            .publish((Symbol::new(&env, "match_cancelled"),), (match_id,));
        Ok(())
    }
    /// Play a move: a path of squares, one step or a multi-jump
    /// chain, validated against the match variant. A winning move
    /// settles the match immediately.
    pub fn make_move(
        env: Env,
        player: Address,
        match_id: u64,
        path: Vec<u32>,
    ) -> Result<(), Error> {
        player.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Active {
            return Err(Error::MatchNotActive);
        }
        if player != game.turn {
            return Err(Error::NotYourTurn);
        }
        let side = if player == game.player_light {
            rules::Side::Light
        } else {
            rules::Side::Dark
        };
        let board_len = rules::board_len(game.variant);
        let mut board = [0u8; 100];
        game.board.copy_into_slice(&mut board[..board_len]);
        if path.len() > 32 {
            return Err(Error::InvalidMove);
        }
        let mut squares = [0u32; 32];
        for (i, sq) in path.iter().enumerate() {
            squares[i] = sq;
        }
        let applied = rules::apply_move(
            &board[..board_len],
            game.variant,
            side,
            &squares[..path.len() as usize],
        )
        .map_err(|e| match e {
            rules::MoveError::CaptureRequired => Error::CaptureRequired,
            rules::MoveError::Invalid => Error::InvalidMove,
        })?;

        game.board = Bytes::from_slice(&env, &applied.board[..board_len]);
        game.move_count += 1;
        if game.draw_offered_by.is_some() && game.move_count - game.draw_offered_at_move >= 2 {
            game.draw_offered_by = None;
        }
        let dark = match &game.player_dark {
            Some(dark) => dark.clone(),
            None => return Err(Error::MatchNotActive),
        };
        game.turn = if side == rules::Side::Light {
            dark
        } else {
            game.player_light.clone()
        };
        game.move_deadline = env.ledger().timestamp() + game.seconds_per_move;
        env.events().publish(
            (Symbol::new(&env, "move_made"),),
            (match_id, player.clone(), path),
        );
        if rules::has_won(&applied.board[..board_len], game.variant, side) {
            settle(
                &env,
                &config,
                &mut game,
                Some(player),
                Symbol::new(&env, "win"),
            );
        }
        storage::set_match(&env, &game);
        Ok(())
    }
}

/// Stake must sit inside the global min/max and inside the bracket
/// cap for the given rating.
fn validate_stake(config: &Config, stake: i128, rating: u32) -> Result<(), Error> {
    if stake < config.min_stake || stake > config.max_stake || stake > stake_cap(config, rating) {
        return Err(Error::StakeOutOfRange);
    }
    Ok(())
}

/// Maximum stake for a rating bracket, as a fraction of `max_stake`:
/// 1000–1199 → 25%, 1200–1399 → 50%, 1400–1599 → 75%, 1600+ → 100%.
/// Ratings below 1000 use the lowest bracket.
fn stake_cap(config: &Config, rating: u32) -> i128 {
    let percent: i128 = match rating {
        0..=1199 => 25,
        1200..=1399 => 50,
        1400..=1599 => 75,
        _ => 100,
    };
    config.max_stake * percent / 100
}

/// Expected score in basis points for the higher-rated player.
fn expected_bp(gap: u32) -> i32 {
    match gap {
        0..=99 => 5000,
        100..=199 => 6400,
        200..=299 => 7600,
        300..=399 => 8500,
        _ => 9100,
    }
}

fn updated_rating(rating: u32, opponent: u32, actual_bp: i32, k_factor: u32) -> u32 {
    let gap = rating.abs_diff(opponent);
    let expected = if rating >= opponent {
        expected_bp(gap)
    } else {
        10_000 - expected_bp(gap)
    };
    let delta = k_factor as i32 * (actual_bp - expected) / 10_000;
    let updated = rating as i32 + delta;
    if updated < 100 {
        100
    } else {
        updated as u32
    }
}

/// The one settlement path for every finish: payout, ratings,
/// stats, status, events. `winner` is None for a draw.
fn settle(env: &Env, config: &Config, game: &mut Match, winner: Option<Address>, reason: Symbol) {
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
    light_stats.rating = updated_rating(light_old, dark_old, light_actual, config.k_factor);
    dark_stats.rating = updated_rating(dark_old, light_old, dark_actual, config.k_factor);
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
