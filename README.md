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

`initialize`, `create_match`, `accept_match`, `cancel_match`,
`make_move`, `offer_draw`, `accept_draw`, `resign`, `claim_timeout`,
`get_match`, `get_rating`, `get_stats`. Full signatures and events are
in the contract spec (`checkersmate-docs`).

## Quick start

```sh
stellar contract build
cargo test
```

Toolchain: Rust 1.100.1, `wasm32v1-none` target, Stellar CLI 30.0.1,
soroban-sdk 29.0.1. Testnet USDC:
`CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`.

Deploy (testnet) and `initialize` once — see `scripts/deploy-testnet.sh`
when it lands with the build. Mainnet only after testnet is proven.

## Contributing

See CONTRIBUTING.md. Security reports: see SECURITY.md. The contract
is unaudited.
