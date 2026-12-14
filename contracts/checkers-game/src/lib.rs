#![no_std]

mod errors;
mod storage;
mod types;

use soroban_sdk::{contract, contractimpl};

#[contract]
pub struct CheckersGame;

#[contractimpl]
impl CheckersGame {}
