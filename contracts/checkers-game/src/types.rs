use soroban_sdk::{contracttype, Address, Bytes};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    Config,
    NextMatchId,
    Match(u64),
    Player(Address),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub admin: Address,
    pub usdc: Address,
    pub min_stake: i128,
    pub max_stake: i128,
    pub k_factor: u32,
    pub default_rating: u32,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum MatchStatus {
    Open,
    Active,
    Finished,
    Cancelled,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Variant {
    English,
    International,
    Brazilian,
    Russian,
    Pool,
    Italian,
    Spanish,
    Turkish,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Match {
    pub id: u64,
    pub player_light: Address,
    pub player_dark: Option<Address>,
    pub board: Bytes,
    pub turn: Address,
    pub stake: i128,
    pub status: MatchStatus,
    pub winner: Option<Address>,
    pub seconds_per_move: u64,
    pub move_deadline: u64,
    pub move_count: u32,
    pub draw_offered_by: Option<Address>,
    pub draw_offered_at_move: u32,
    pub variant: Variant,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct PlayerStats {
    pub rating: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub matches_played: u32,
}
