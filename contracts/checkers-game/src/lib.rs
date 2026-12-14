#![no_std]

mod errors;
mod ratings;
mod rules;
mod settlement;
mod storage;
#[cfg(test)]
mod test;
mod types;

use soroban_sdk::{contract, contractimpl, token, Address, Bytes, Env, Symbol, Vec};

use crate::errors::Error;
use crate::types::{Config, Match, MatchStatus, PlayerStats, Variant};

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
    #[allow(deprecated)] // events use the spec's topic/data format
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
            env.current_contract_address(),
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
    #[allow(deprecated)] // events use the spec's topic/data format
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
            env.current_contract_address(),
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
    #[allow(deprecated)] // events use the spec's topic/data format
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
    #[allow(deprecated)] // events use the spec's topic/data format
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
            settlement::settle(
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
    /// Offer a draw. The offer stays valid for 2 moves.
    #[allow(deprecated)] // events use the spec's topic/data format
    pub fn offer_draw(env: Env, player: Address, match_id: u64) -> Result<(), Error> {
        player.require_auth();
        storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Active {
            return Err(Error::MatchNotActive);
        }
        if player != game.player_light && Some(&player) != game.player_dark.as_ref() {
            return Err(Error::NotParticipant);
        }
        game.draw_offered_by = Some(player.clone());
        game.draw_offered_at_move = game.move_count;
        storage::set_match(&env, &game);
        env.events()
            .publish((Symbol::new(&env, "draw_offered"),), (match_id, player));
        Ok(())
    }

    /// Accept the opponent's draw offer while it is still valid.
    /// Splits the pot and updates both ratings as a draw.
    #[allow(deprecated)] // events use the spec's topic/data format
    pub fn accept_draw(env: Env, player: Address, match_id: u64) -> Result<(), Error> {
        player.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Active {
            return Err(Error::MatchNotActive);
        }
        if player != game.player_light && Some(&player) != game.player_dark.as_ref() {
            return Err(Error::NotParticipant);
        }
        match &game.draw_offered_by {
            None => return Err(Error::DrawNotOffered),
            Some(offerer) if *offerer == player => return Err(Error::NotDrawOffer),
            Some(_) => {}
        }
        if game.move_count - game.draw_offered_at_move >= 2 {
            return Err(Error::DrawNotOffered);
        }
        env.events()
            .publish((Symbol::new(&env, "draw_accepted"),), (match_id,));
        settlement::settle(&env, &config, &mut game, None, Symbol::new(&env, "draw"));
        storage::set_match(&env, &game);
        Ok(())
    }
    /// Resign an active match. The opponent takes the pot.
    pub fn resign(env: Env, player: Address, match_id: u64) -> Result<(), Error> {
        player.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Active {
            return Err(Error::MatchNotActive);
        }
        let dark = match &game.player_dark {
            Some(dark) => dark.clone(),
            None => return Err(Error::MatchNotActive),
        };
        let winner = if player == game.player_light {
            dark
        } else if player == dark {
            game.player_light.clone()
        } else {
            return Err(Error::NotParticipant);
        };
        settlement::settle(
            &env,
            &config,
            &mut game,
            Some(winner),
            Symbol::new(&env, "resign"),
        );
        storage::set_match(&env, &game);
        Ok(())
    }
    /// Claim a timeout win. Anyone may call once the player to move
    /// has let the deadline pass; that player forfeits.
    pub fn claim_timeout(env: Env, caller: Address, match_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let config = storage::get_config(&env)?;
        let mut game = storage::get_match(&env, match_id)?;
        if game.status != MatchStatus::Active {
            return Err(Error::MatchNotActive);
        }
        if env.ledger().timestamp() <= game.move_deadline {
            return Err(Error::DeadlineNotPassed);
        }
        let dark = match &game.player_dark {
            Some(dark) => dark.clone(),
            None => return Err(Error::MatchNotActive),
        };
        let winner = if game.turn == game.player_light {
            dark
        } else {
            game.player_light.clone()
        };
        settlement::settle(
            &env,
            &config,
            &mut game,
            Some(winner),
            Symbol::new(&env, "timeout"),
        );
        storage::set_match(&env, &game);
        Ok(())
    }
    /// Read a match by id.
    pub fn get_match(env: Env, match_id: u64) -> Result<Match, Error> {
        storage::get_config(&env)?;
        storage::get_match(&env, match_id)
    }

    /// A player's rating, or the default 1000 with no record.
    pub fn get_rating(env: Env, player: Address) -> Result<u32, Error> {
        let config = storage::get_config(&env)?;
        Ok(storage::player_or_default(&env, &config, &player).rating)
    }

    /// A player's record; zero counts and the default rating with
    /// no record.
    pub fn get_stats(env: Env, player: Address) -> Result<PlayerStats, Error> {
        let config = storage::get_config(&env)?;
        Ok(storage::player_or_default(&env, &config, &player))
    }
}

/// Stake must sit inside the global min/max and inside the bracket
/// cap for the given rating.
fn validate_stake(config: &Config, stake: i128, rating: u32) -> Result<(), Error> {
    if stake < config.min_stake
        || stake > config.max_stake
        || stake > ratings::stake_cap(config, rating)
    {
        return Err(Error::StakeOutOfRange);
    }
    Ok(())
}
