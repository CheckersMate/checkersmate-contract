use soroban_sdk::contracterror;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    MatchNotFound = 3,
    MatchNotOpen = 4,
    MatchNotActive = 5,
    NotYourTurn = 6,
    NotParticipant = 7,
    NotInvitedOpponent = 8,
    RatingGapTooLarge = 9,
    InvalidMove = 10,
    CaptureRequired = 11,
    StakeOutOfRange = 12,
    StakeMismatch = 13,
    DrawNotOffered = 14,
    NotDrawOffer = 15,
    DeadlineNotPassed = 16,
    InvalidTimeControl = 17,
    RatingFloor = 18,
}
