#![no_std]

mod errors;
mod storage;
#[cfg(test)]
mod test;
mod types;

use soroban_sdk::{contract, contractimpl, token, Address, Bytes, Env, Symbol};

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
            board: initial_board(&env, variant),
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

/// Starting position. Light sits on the near rows and moves toward
/// row 0; dark sits on the far rows. Values: 1 light man, 3 dark man.
fn initial_board(env: &Env, variant: Variant) -> Bytes {
    let n: usize = if variant == Variant::International {
        10
    } else {
        8
    };
    let mut board = [0u8; 100];
    if variant == Variant::Turkish {
        // All 64 squares are used; each side fills its second and
        // third rows, leaving the back rank empty for crowning.
        for col in 0..8 {
            board[8 + col] = 3;
            board[16 + col] = 3;
            board[40 + col] = 1;
            board[48 + col] = 1;
        }
    } else {
        let rows = if n == 10 { 4 } else { 3 };
        for row in 0..n {
            for col in 0..n {
                if (row + col) % 2 == 1 {
                    if row < rows {
                        board[row * n + col] = 3;
                    } else if row >= n - rows {
                        board[row * n + col] = 1;
                    }
                }
            }
        }
    }
    Bytes::from_slice(env, &board[..n * n])
}
