use soroban_sdk::testutils::Address as _;
use soroban_sdk::{token, Address, Env};

use crate::errors::Error;
use crate::{CheckersGame, CheckersGameClient};

pub const MIN_STAKE: i128 = 10_000_000; // 1 USDC
pub const MAX_STAKE: i128 = 100_000_000; // 10 USDC

pub struct Setup {
    pub env: Env,
    pub client: CheckersGameClient<'static>,
    pub admin: Address,
    pub usdc: Address,
}

pub fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let usdc = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let contract_id = env.register(CheckersGame, ());
    let client = CheckersGameClient::new(&env, &contract_id);
    client.initialize(&admin, &usdc, &MIN_STAKE, &MAX_STAKE, &32);
    Setup {
        env,
        client,
        admin,
        usdc,
    }
}

pub fn mint(setup: &Setup, to: &Address, amount: i128) {
    token::StellarAssetClient::new(&setup.env, &setup.usdc).mint(to, &amount);
}

pub fn balance(setup: &Setup, who: &Address) -> i128 {
    token::Client::new(&setup.env, &setup.usdc).balance(who)
}

pub fn contract_balance(setup: &Setup) -> i128 {
    balance(setup, &setup.client.address)
}

#[test]
fn initialize_twice_fails() {
    let s = setup();
    let result = s
        .client
        .try_initialize(&s.admin, &s.usdc, &MIN_STAKE, &MAX_STAKE, &32);
    assert_eq!(result, Err(Ok(Error::AlreadyInitialized)));
}

#[test]
fn initialize_bad_stake_range_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let usdc = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let client = CheckersGameClient::new(&env, &env.register(CheckersGame, ()));
    assert_eq!(
        client.try_initialize(&admin, &usdc, &0, &MAX_STAKE, &32),
        Err(Ok(Error::StakeOutOfRange))
    );
    assert_eq!(
        client.try_initialize(&admin, &usdc, &MAX_STAKE, &MIN_STAKE, &32),
        Err(Ok(Error::StakeOutOfRange))
    );
}

use crate::storage;
use crate::types::{MatchStatus, Variant};

pub fn read_match(setup: &Setup, id: u64) -> crate::types::Match {
    setup
        .env
        .as_contract(&setup.client.address, || storage::get_match(&setup.env, id))
        .expect("match exists")
}

pub fn funded_player(setup: &Setup) -> Address {
    let player = Address::generate(&setup.env);
    mint(setup, &player, 1_000_000_000);
    player
}

/// A new player is rated 1000, so their bracket cap is 25% of the
/// 10 USDC max: 2.5 USDC.
pub const NEW_PLAYER_MAX_STAKE: i128 = 25_000_000;

#[test]
fn create_open_and_direct_challenge() {
    let s = setup();
    let creator = funded_player(&s);
    let opponent = funded_player(&s);
    let open_id = s.client.create_match(
        &creator,
        &None,
        &NEW_PLAYER_MAX_STAKE,
        &3600,
        &Variant::English,
    );
    assert_eq!(open_id, 1);
    let game = read_match(&s, open_id);
    assert_eq!(game.status, MatchStatus::Open);
    assert_eq!(game.player_light, creator);
    assert_eq!(game.player_dark, None);
    assert_eq!(game.board.len(), 64);
    assert_eq!(balance(&s, &creator), 1_000_000_000 - NEW_PLAYER_MAX_STAKE);
    assert_eq!(contract_balance(&s), NEW_PLAYER_MAX_STAKE);

    let direct_id = s.client.create_match(
        &creator,
        &Some(opponent.clone()),
        &MIN_STAKE,
        &60,
        &Variant::International,
    );
    assert_eq!(direct_id, 2);
    let game = read_match(&s, direct_id);
    assert_eq!(game.player_dark, Some(opponent));
    assert_eq!(game.board.len(), 100);
}

#[test]
fn create_stake_out_of_range_fails() {
    let s = setup();
    let creator = funded_player(&s);
    // Below global min.
    assert_eq!(
        s.client
            .try_create_match(&creator, &None, &(MIN_STAKE - 1), &3600, &Variant::English),
        Err(Ok(Error::StakeOutOfRange))
    );
    // Above the new-player bracket cap but inside global max.
    assert_eq!(
        s.client.try_create_match(
            &creator,
            &None,
            &(NEW_PLAYER_MAX_STAKE + 1),
            &3600,
            &Variant::English
        ),
        Err(Ok(Error::StakeOutOfRange))
    );
    // Above global max.
    assert_eq!(
        s.client
            .try_create_match(&creator, &None, &(MAX_STAKE + 1), &3600, &Variant::English),
        Err(Ok(Error::StakeOutOfRange))
    );
}

#[test]
fn create_bad_time_control_fails() {
    let s = setup();
    let creator = funded_player(&s);
    assert_eq!(
        s.client
            .try_create_match(&creator, &None, &MIN_STAKE, &59, &Variant::English),
        Err(Ok(Error::InvalidTimeControl))
    );
    assert_eq!(
        s.client
            .try_create_match(&creator, &None, &MIN_STAKE, &604_801, &Variant::English),
        Err(Ok(Error::InvalidTimeControl))
    );
}
