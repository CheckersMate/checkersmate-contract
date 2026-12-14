extern crate std;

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

pub fn active_match(setup: &Setup, variant: Variant) -> (u64, Address, Address) {
    let creator = funded_player(setup);
    let acceptor = funded_player(setup);
    let id = setup
        .client
        .create_match(&creator, &None, &MIN_STAKE, &3600, &variant);
    setup.client.accept_match(&acceptor, &id);
    (id, creator, acceptor)
}

fn set_rating(setup: &Setup, player: &Address, rating: u32) {
    setup.env.as_contract(&setup.client.address, || {
        storage::set_player(
            &setup.env,
            player,
            &crate::types::PlayerStats {
                rating,
                wins: 0,
                losses: 0,
                draws: 0,
                matches_played: 0,
            },
        )
    });
}

#[test]
fn accept_starts_match_and_first_mover_by_variant() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Active);
    assert_eq!(game.player_dark, Some(acceptor.clone()));
    // English: dark (the acceptor) moves first.
    assert_eq!(game.turn, acceptor);
    assert!(game.move_deadline > 0);
    assert_eq!(contract_balance(&s), 2 * MIN_STAKE);

    let (id2, creator2, _acceptor2) = active_match(&s, Variant::Brazilian);
    // Brazilian: light (the creator) moves first.
    assert_eq!(read_match(&s, id2).turn, creator2);
    let _ = creator;
}

#[test]
fn accept_own_challenge_and_double_accept_fail() {
    let s = setup();
    let creator = funded_player(&s);
    let acceptor = funded_player(&s);
    let id = s
        .client
        .create_match(&creator, &None, &MIN_STAKE, &3600, &Variant::English);
    assert_eq!(
        s.client.try_accept_match(&creator, &id),
        Err(Ok(Error::NotParticipant))
    );
    s.client.accept_match(&acceptor, &id);
    let third = funded_player(&s);
    assert_eq!(
        s.client.try_accept_match(&third, &id),
        Err(Ok(Error::MatchNotOpen))
    );
}

#[test]
fn accept_direct_challenge_wrong_player_fails() {
    let s = setup();
    let creator = funded_player(&s);
    let invited = funded_player(&s);
    let other = funded_player(&s);
    let id = s.client.create_match(
        &creator,
        &Some(invited.clone()),
        &MIN_STAKE,
        &3600,
        &Variant::Russian,
    );
    assert_eq!(
        s.client.try_accept_match(&other, &id),
        Err(Ok(Error::NotInvitedOpponent))
    );
    s.client.accept_match(&invited, &id);
    assert_eq!(read_match(&s, id).status, MatchStatus::Active);
}

#[test]
fn accept_rating_gap_and_bracket_cap_fail() {
    let s = setup();
    let creator = funded_player(&s);
    let acceptor = funded_player(&s);
    set_rating(&s, &creator, 1600);
    // Creator at 1600 may stake up to the full 10 USDC.
    let id = s
        .client
        .create_match(&creator, &None, &MAX_STAKE, &3600, &Variant::English);
    // Acceptor is a new 1000 player: gap 600 > 400.
    assert_eq!(
        s.client.try_accept_match(&acceptor, &id),
        Err(Ok(Error::RatingGapTooLarge))
    );
    // Within gap (1400 vs 1600) but stake above the 1400 bracket cap
    // of 75% of max.
    set_rating(&s, &acceptor, 1400);
    assert_eq!(
        s.client.try_accept_match(&acceptor, &id),
        Err(Ok(Error::StakeOutOfRange))
    );
}

#[test]
fn cancel_refunds_exactly_the_stake() {
    let s = setup();
    let creator = funded_player(&s);
    let before = balance(&s, &creator);
    let id = s.client.create_match(
        &creator,
        &None,
        &NEW_PLAYER_MAX_STAKE,
        &3600,
        &Variant::Pool,
    );
    s.client.cancel_match(&creator, &id);
    assert_eq!(balance(&s, &creator), before);
    assert_eq!(contract_balance(&s), 0);
    assert_eq!(read_match(&s, id).status, MatchStatus::Cancelled);
}

#[test]
fn cancel_active_match_fails() {
    let s = setup();
    let (id, creator, _acceptor) = active_match(&s, Variant::English);
    assert_eq!(
        s.client.try_cancel_match(&creator, &id),
        Err(Ok(Error::MatchNotOpen))
    );
}

use soroban_sdk::Vec as SVec;

pub fn path(setup: &Setup, squares: &[u32]) -> SVec<u32> {
    SVec::from_slice(&setup.env, squares)
}

pub fn edit_match(setup: &Setup, id: u64, edit: impl Fn(&mut crate::types::Match)) {
    setup.env.as_contract(&setup.client.address, || {
        let mut game = storage::get_match(&setup.env, id).expect("match");
        edit(&mut game);
        storage::set_match(&setup.env, &game);
    });
}

#[test]
fn make_move_wrong_turn_and_invalid_move_fail() {
    let s = setup();
    // English: dark (acceptor) moves first.
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    assert_eq!(
        s.client.try_make_move(&creator, &id, &path(&s, &[44, 35])),
        Err(Ok(Error::NotYourTurn))
    );
    // Dark man cannot move backward or two squares quietly.
    assert_eq!(
        s.client.try_make_move(&acceptor, &id, &path(&s, &[17, 8])),
        Err(Ok(Error::InvalidMove))
    );
    assert_eq!(
        s.client.try_make_move(&acceptor, &id, &path(&s, &[17, 35])),
        Err(Ok(Error::InvalidMove))
    );
    // Legal dark move: (2,1) -> (3,2).
    s.client.make_move(&acceptor, &id, &path(&s, &[17, 26]));
    let game = read_match(&s, id);
    assert_eq!(game.turn, creator);
    assert_eq!(game.move_count, 1);
}

#[test]
fn make_move_capture_required() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    s.client.make_move(&acceptor, &id, &path(&s, &[17, 26])); // dark (2,1)->(3,2)
    s.client.make_move(&creator, &id, &path(&s, &[44, 35])); // light (5,4)->(4,3)
                                                             // Dark must capture (3,2)x(4,3)->(5,4); a quiet move is refused.
    assert_eq!(
        s.client.try_make_move(&acceptor, &id, &path(&s, &[21, 30])),
        Err(Ok(Error::CaptureRequired))
    );
    s.client.make_move(&acceptor, &id, &path(&s, &[26, 44]));
    let game = read_match(&s, id);
    assert_eq!(game.board.get(35), Some(0));
    assert_eq!(game.board.get(44), Some(3));
}

#[test]
fn make_move_multi_jump_and_winning_move_settles() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    // Position: light man (6,1), dark men (5,2) and (3,4), light to
    // move. The double jump captures both dark pieces and wins.
    edit_match(&s, id, |game| {
        let mut board = [0u8; 64];
        board[49] = 1;
        board[42] = 3;
        board[28] = 3;
        game.board = soroban_sdk::Bytes::from_slice(&s.env, &board);
        game.turn = creator.clone();
    });
    let creator_before = balance(&s, &creator);
    s.client.make_move(&creator, &id, &path(&s, &[49, 35, 21]));
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, Some(creator.clone()));
    // Winner receives the whole pot; escrow is empty.
    assert_eq!(balance(&s, &creator), creator_before + 2 * MIN_STAKE);
    assert_eq!(contract_balance(&s), 0);
    // Both started at 1000: winner +16, loser -16.
    let (light_stats, dark_stats) = s.env.as_contract(&s.client.address, || {
        let config = storage::get_config(&s.env).expect("config");
        (
            storage::player_or_default(&s.env, &config, &creator),
            storage::player_or_default(&s.env, &config, &acceptor),
        )
    });
    assert_eq!(light_stats.rating, 1016);
    assert_eq!(dark_stats.rating, 984);
    assert_eq!(light_stats.wins, 1);
    assert_eq!(dark_stats.losses, 1);
}

#[test]
fn settle_draw_splits_pot_and_moves_ratings() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    // Give the creator a 1400 rating so a draw moves both ratings.
    set_rating(&s, &creator, 1400);
    let creator_before = balance(&s, &creator);
    let acceptor_before = balance(&s, &acceptor);
    s.env.as_contract(&s.client.address, || {
        let config = storage::get_config(&s.env).expect("config");
        let mut game = storage::get_match(&s.env, id).expect("match");
        crate::settlement::settle(
            &s.env,
            &config,
            &mut game,
            None,
            soroban_sdk::Symbol::new(&s.env, "draw"),
        );
        storage::set_match(&s.env, &game);
    });
    // Each player gets their stake back; escrow is empty.
    assert_eq!(balance(&s, &creator), creator_before + MIN_STAKE);
    assert_eq!(balance(&s, &acceptor), acceptor_before + MIN_STAKE);
    assert_eq!(contract_balance(&s), 0);
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, None);
    // 1400 vs 1000 draw: favourite -13, underdog +13.
    let (light_stats, dark_stats) = s.env.as_contract(&s.client.address, || {
        let config = storage::get_config(&s.env).expect("config");
        (
            storage::player_or_default(&s.env, &config, &creator),
            storage::player_or_default(&s.env, &config, &acceptor),
        )
    });
    assert_eq!(light_stats.rating, 1387);
    assert_eq!(dark_stats.rating, 1013);
    assert_eq!(light_stats.draws, 1);
    assert_eq!(dark_stats.draws, 1);
    assert_eq!(light_stats.matches_played, 1);
}

#[test]
fn draw_offer_and_accept_splits_pot() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    // No offer yet.
    assert_eq!(
        s.client.try_accept_draw(&acceptor, &id),
        Err(Ok(Error::DrawNotOffered))
    );
    s.client.offer_draw(&creator, &id);
    // The offerer cannot accept their own offer.
    assert_eq!(
        s.client.try_accept_draw(&creator, &id),
        Err(Ok(Error::NotDrawOffer))
    );
    let creator_before = balance(&s, &creator);
    let acceptor_before = balance(&s, &acceptor);
    s.client.accept_draw(&acceptor, &id);
    assert_eq!(balance(&s, &creator), creator_before + MIN_STAKE);
    assert_eq!(balance(&s, &acceptor), acceptor_before + MIN_STAKE);
    assert_eq!(contract_balance(&s), 0);
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, None);
}

#[test]
fn draw_offer_expires_after_two_moves() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    s.client.offer_draw(&creator, &id);
    // Two moves pass; the offer is cleared by the second move.
    s.client.make_move(&acceptor, &id, &path(&s, &[17, 26]));
    assert_eq!(read_match(&s, id).draw_offered_by, Some(creator.clone()));
    s.client.make_move(&creator, &id, &path(&s, &[44, 35]));
    assert_eq!(read_match(&s, id).draw_offered_by, None);
    assert_eq!(
        s.client.try_accept_draw(&acceptor, &id),
        Err(Ok(Error::DrawNotOffered))
    );
}

#[test]
fn draw_offer_by_non_participant_fails() {
    let s = setup();
    let (id, _creator, _acceptor) = active_match(&s, Variant::English);
    let outsider = funded_player(&s);
    assert_eq!(
        s.client.try_offer_draw(&outsider, &id),
        Err(Ok(Error::NotParticipant))
    );
}

#[test]
fn resign_pays_opponent_and_updates_ratings() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::Brazilian);
    let acceptor_before = balance(&s, &acceptor);
    s.client.resign(&creator, &id);
    assert_eq!(balance(&s, &acceptor), acceptor_before + 2 * MIN_STAKE);
    assert_eq!(contract_balance(&s), 0);
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, Some(acceptor.clone()));
    // Resigning a finished match fails.
    assert_eq!(
        s.client.try_resign(&acceptor, &id),
        Err(Ok(Error::MatchNotActive))
    );
}

#[test]
fn resign_by_non_participant_fails() {
    let s = setup();
    let (id, _creator, _acceptor) = active_match(&s, Variant::English);
    let outsider = funded_player(&s);
    assert_eq!(
        s.client.try_resign(&outsider, &id),
        Err(Ok(Error::NotParticipant))
    );
}

#[test]
fn claim_timeout_before_deadline_fails_after_pays() {
    use soroban_sdk::testutils::Ledger as _;
    let s = setup();
    // English: dark to move, 3600 seconds per move.
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    assert_eq!(
        s.client.try_claim_timeout(&creator, &id),
        Err(Ok(Error::DeadlineNotPassed))
    );
    let deadline = read_match(&s, id).move_deadline;
    s.env.ledger().with_mut(|ledger| {
        ledger.timestamp = deadline + 1;
    });
    // Anyone may claim; dark (to move) forfeits to light.
    let outsider = funded_player(&s);
    let creator_before = balance(&s, &creator);
    s.client.claim_timeout(&outsider, &id);
    assert_eq!(balance(&s, &creator), creator_before + 2 * MIN_STAKE);
    assert_eq!(contract_balance(&s), 0);
    let game = read_match(&s, id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, Some(creator));
    let _ = acceptor;
}

#[test]
fn read_functions() {
    let s = setup();
    assert_eq!(s.client.try_get_match(&999), Err(Ok(Error::MatchNotFound)));
    let newcomer = Address::generate(&s.env);
    assert_eq!(s.client.get_rating(&newcomer), 1000);
    let stats = s.client.get_stats(&newcomer);
    assert_eq!(stats.rating, 1000);
    assert_eq!(stats.wins, 0);
    assert_eq!(stats.losses, 0);
    assert_eq!(stats.draws, 0);
    assert_eq!(stats.matches_played, 0);

    let (id, creator, _acceptor) = active_match(&s, Variant::Turkish);
    let game = s.client.get_match(&id);
    assert_eq!(game.id, id);
    assert_eq!(game.player_light, creator);
    assert_eq!(game.board.len(), 64);
}

// --- Full match-flow integration tests ---

fn events_debug(setup: &Setup) -> std::string::String {
    use soroban_sdk::testutils::Events as _;
    std::format!("{:?}", setup.env.events().all())
}

#[test]
fn flow_create_play_draw() {
    let s = setup();
    let creator = funded_player(&s);
    let acceptor = funded_player(&s);
    let id = s.client.create_match(
        &creator,
        &Some(acceptor.clone()),
        &MIN_STAKE,
        &3600,
        &Variant::English,
    );
    let mut events = events_debug(&s);
    s.client.accept_match(&acceptor, &id);
    events += &events_debug(&s);
    s.client.make_move(&acceptor, &id, &path(&s, &[17, 26]));
    events += &events_debug(&s);
    s.client.make_move(&creator, &id, &path(&s, &[44, 35]));
    s.client.make_move(&acceptor, &id, &path(&s, &[26, 44])); // capture
    s.client.offer_draw(&creator, &id);
    events += &events_debug(&s);
    s.client.accept_draw(&acceptor, &id);
    events += &events_debug(&s);

    let game = s.client.get_match(&id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, None);
    assert_eq!(game.move_count, 3);
    assert_eq!(contract_balance(&s), 0);
    // Equal ratings: a draw changes nothing.
    assert_eq!(s.client.get_rating(&creator), 1000);
    assert_eq!(s.client.get_rating(&acceptor), 1000);
    assert_eq!(s.client.get_stats(&creator).draws, 1);

    for expected in [
        "match_created",
        "match_accepted",
        "move_made",
        "draw_offered",
        "draw_accepted",
        "match_finished",
        "rating_updated",
    ] {
        assert!(events.contains(expected), "missing event {expected}");
    }
}

#[test]
fn flow_create_play_timeout() {
    use soroban_sdk::testutils::Ledger as _;
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::Brazilian);
    // Brazilian: light moves first, then dark lets the clock run out.
    s.client.make_move(&creator, &id, &path(&s, &[42, 35]));
    let deadline = s.client.get_match(&id).move_deadline;
    s.env.ledger().with_mut(|ledger| {
        ledger.timestamp = deadline + 1;
    });
    s.client.claim_timeout(&creator, &id);
    let game = s.client.get_match(&id);
    assert_eq!(game.winner, Some(creator.clone()));
    assert_eq!(s.client.get_rating(&creator), 1016);
    assert_eq!(s.client.get_rating(&acceptor), 984);
    assert_eq!(contract_balance(&s), 0);
}

#[test]
fn flow_win_by_block_settles() {
    let s = setup();
    let (id, creator, acceptor) = active_match(&s, Variant::English);
    // Dark men (6,1), (7,0) and (7,2) block each other and the
    // edge; any light move leaves dark with no legal move.
    edit_match(&s, id, |game| {
        let mut board = [0u8; 64];
        board[49] = 3; // dark man (6,1)
        board[56] = 3; // dark man (7,0)
        board[58] = 3; // dark man (7,2)
        board[7] = 2; // light king (0,7)
        game.board = soroban_sdk::Bytes::from_slice(&s.env, &board);
        game.turn = creator.clone();
    });
    s.client.make_move(&creator, &id, &path(&s, &[7, 14]));
    let game = s.client.get_match(&id);
    assert_eq!(game.status, MatchStatus::Finished);
    assert_eq!(game.winner, Some(creator));
    assert_eq!(contract_balance(&s), 0);
    let _ = acceptor;
}

#[test]
fn flow_escrow_isolated_between_matches() {
    let s = setup();
    let (id1, creator1, _acceptor1) = active_match(&s, Variant::English);
    let (id2, _creator2, _acceptor2) = active_match(&s, Variant::Russian);
    assert_eq!(contract_balance(&s), 4 * MIN_STAKE);
    s.client.resign(&creator1, &id1);
    // One pot paid out; the other match's escrow is untouched.
    assert_eq!(contract_balance(&s), 2 * MIN_STAKE);
    assert_eq!(s.client.get_match(&id2).status, MatchStatus::Active);
}

#[test]
fn flow_cancel_direct_challenge_refunds() {
    let s = setup();
    let creator = funded_player(&s);
    let invited = funded_player(&s);
    let before = balance(&s, &creator);
    let id = s.client.create_match(
        &creator,
        &Some(invited),
        &NEW_PLAYER_MAX_STAKE,
        &604_800,
        &Variant::Turkish,
    );
    s.client.cancel_match(&creator, &id);
    assert_eq!(balance(&s, &creator), before);
    assert_eq!(s.client.get_match(&id).status, MatchStatus::Cancelled);
    // A cancelled match cannot be accepted or played.
    assert_eq!(
        s.client.try_accept_match(&funded_player(&s), &id),
        Err(Ok(Error::MatchNotOpen))
    );
}
