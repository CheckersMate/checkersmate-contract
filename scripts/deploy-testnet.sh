#!/bin/bash
# Deploy CheckersGame to Stellar testnet and initialize it.
# Usage: STELLAR_IDENTITY=<identity> ADMIN=<G... address> ./scripts/deploy-testnet.sh
# The admin must sign the initialize call, so ADMIN should be the
# address of STELLAR_IDENTITY.
set -euo pipefail

: "${STELLAR_IDENTITY:?set STELLAR_IDENTITY to a stellar CLI identity}"
: "${ADMIN:?set ADMIN to the admin account address}"

# Testnet USDC Stellar Asset Contract.
USDC="CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA"
MIN_STAKE=10000000   # 1 USDC in stroops
MAX_STAKE=100000000  # 10 USDC in stroops
K_FACTOR=32

cd "$(dirname "$0")/.."

stellar contract build

CONTRACT_ID=$(stellar contract deploy \
  --wasm target/wasm32v1-none/release/checkers_game.wasm \
  --source "$STELLAR_IDENTITY" \
  --network testnet)

echo "Deployed: $CONTRACT_ID"

stellar contract invoke \
  --id "$CONTRACT_ID" \
  --source "$STELLAR_IDENTITY" \
  --network testnet \
  -- initialize \
  --admin "$ADMIN" \
  --usdc "$USDC" \
  --min_stake "$MIN_STAKE" \
  --max_stake "$MAX_STAKE" \
  --k_factor "$K_FACTOR"

echo "Initialized CheckersGame on testnet"
echo "CONTRACT_ID=$CONTRACT_ID"
