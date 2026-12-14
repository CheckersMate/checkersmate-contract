#![no_std]

mod errors;

use soroban_sdk::{contract, contractimpl};

#[contract]
pub struct CheckersGame;

#[contractimpl]
impl CheckersGame {}
