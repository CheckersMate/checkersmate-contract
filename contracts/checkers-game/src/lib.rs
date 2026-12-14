#![no_std]

mod errors;
mod storage;
#[cfg(test)]
mod test;
mod types;

use soroban_sdk::{contract, contractimpl, Address, Env};

use crate::errors::Error;
use crate::types::Config;

const DEFAULT_RATING: u32 = 1000;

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
}
