#![no_std]

mod errors;
mod types;

use soroban_sdk::{contract, contractimpl};

#[contract]
pub struct CheckersGame;

#[contractimpl]
impl CheckersGame {}
