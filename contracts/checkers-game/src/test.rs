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
