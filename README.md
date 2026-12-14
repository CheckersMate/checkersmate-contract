# CheckersMate Contract

![CheckersMate](assets/banner.png)

Wagered, turn-based checkers on Stellar. One Soroban contract,
`CheckersGame`, holds the whole match lifecycle: challenges, stakes in
USDC, the move clock, and ELO ratings. Settlement, payout and the rating
update happen atomically in one invocation.

## Maintainers

| Name | Contact |
| --- | --- |
| amutacharity6-cloud | [@amutacharity6-cloud](https://github.com/amutacharity6-cloud) on GitHub |

## Community

GitHub Issues in this repo.

## How it works

- Eight variants: English, International, Brazilian, Russian, Pool,
  Italian, Spanish, Turkish. The challenger picks one at match creation.
  Captures are mandatory in every variant. Multi-jumps are submitted as
  one move path.
- First move follows each variant's tradition: dark first in English
  and Pool, light first in the other six.
- Only P2P matches carry stakes, in USDC. Winner takes the pot; a draw
  splits it. Bot games are free, unrated and never touch this contract.
- ELO starts at 1000, K-factor 32, floored at 100. Rating brackets and
  stake caps are enforced here: 200-point brackets from 1000, accept
  only if the rating gap is 400 or less, max stake capped by the
  lower-rated player's bracket (25% / 50% / 75% / 100% of global max).
- Time control is 60 seconds to 7 days per move, chosen by the
  challenger. Miss the deadline and you forfeit on timeout. Draw offers
  stay valid for 2 moves, then clear.
- Min/max stake are set once at `initialize`: 1 USDC minimum, 10 USDC
  maximum. With the bracket caps, a new 1000-rated player risks at most
  2.5 USDC a match and the biggest pot is 20 USDC.

## Functions

State-changing functions take the acting player's address first and
require that player's authorization:

- `initialize(admin, usdc, min_stake, max_stake, k_factor)` — one-time
  setup; the admin must authorize.
- `create_match(creator, opponent, stake, seconds_per_move, variant)`
  — post an open challenge (`opponent` null) or a direct challenge;
  returns the match id. The creator is light.
- `accept_match(acceptor, match_id)` — accept a challenge and start
  the clock. Direct challenges accept only the named opponent; the
  rating gap must be 400 or less and the stake must fit both
  players' bracket caps.
- `cancel_match(creator, match_id)` — cancel an open challenge and
  refund the stake.
- `make_move(player, match_id, path)` — play a path of squares (one
  step or a multi-jump chain), validated against the match variant.
  Captures are mandatory; a winning move settles immediately.
- `offer_draw(player, match_id)` / `accept_draw(player, match_id)` —
  a draw offer stays valid for 2 moves.
- `resign(player, match_id)` — the opponent takes the pot.
- `claim_timeout(caller, match_id)` — anyone may claim once the
  player to move has let the deadline pass.
- `get_match(match_id)`, `get_rating(player)`, `get_stats(player)` —
  read-only. A player with no record has the default rating, 1000.

Events: `match_created`, `match_accepted`, `match_cancelled`,
`move_made`, `match_finished`, `rating_updated`, `draw_offered`,
`draw_accepted`.

## Variants

English, International (10x10), Brazilian, Russian, Pool, Italian
(strict capture priority), Spanish, and Turkish (orthogonal
movement on all 64 squares). Captures are mandatory in every
variant; majority-capture and crowning rules follow each variant.
Dark moves first in English and Pool, light in the other six.

## Quick start

```sh
cargo test
stellar contract build
```

Toolchain: Rust 1.100.1 (pinned in `rust-toolchain.toml`),
`wasm32v1-none` target, Stellar CLI 30.0.1, soroban-sdk 29.0.1.
The compiled contract must stay under the 64 KB Soroban limit;
CI checks the size on every run.

## Deploy

Not deployed yet. Testnet first:

```sh
STELLAR_IDENTITY=<identity> ADMIN=<admin address> ./scripts/deploy-testnet.sh
```

This builds, deploys, and calls `initialize` once with the testnet
USDC contract
(`CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`),
1 USDC minimum stake, 10 USDC maximum, K-factor 32, and prints the
contract ID. The admin must sign the `initialize` call, so `ADMIN`
should be the identity's own address.

Mainnet (`scripts/deploy-mainnet.sh`) only after the testnet
deployment is verified end to end. It needs `STELLAR_MAINNET_RPC_URL`
set to a provider RPC, since there is no public SDF mainnet Soroban
RPC.

## Contributing

See CONTRIBUTING.md. Security reports: see SECURITY.md. The contract
is unaudited.
