#!/bin/bash
# Deploy CheckersGame to Stellar mainnet and initialize it.
# Mainnet only after the testnet deployment is verified end to end.
# There is no public SDF mainnet Soroban RPC, so STELLAR_MAINNET_RPC_URL
# must point at a provider RPC. The admin must sign the initialize
# call, so ADMIN should be the address of STELLAR_IDENTITY.
# Usage: STELLAR_IDENTITY=<identity> ADMIN=<G... address> \
#        STELLAR_MAINNET_RPC_URL=<url> ./scripts/deploy-mainnet.sh
set -euo pipefail

: "${STELLAR_IDENTITY:?set STELLAR_IDENTITY to a stellar CLI identity}"
: "${ADMIN:?set ADMIN to the admin account address}"
: "${STELLAR_MAINNET_RPC_URL:?set STELLAR_MAINNET_RPC_URL to a mainnet Soroban RPC URL}"

# Mainnet USDC Stellar Asset Contract.
USDC="CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75"
MIN_STAKE=10000000   # 1 USDC in stroops
MAX_STAKE=100000000  # 10 USDC in stroops
K_FACTOR=32

cd "$(dirname "$0")/.."

stellar contract build

CONTRACT_ID=$(stellar contract deploy \
  --wasm target/wasm32v1-none/release/checkers_game.wasm \
  --source "$STELLAR_IDENTITY" \
  --rpc-url "$STELLAR_MAINNET_RPC_URL" \
  --network-passphrase "Public Global Stellar Network ; September 2015")

echo "Deployed: $CONTRACT_ID"

stellar contract invoke \
  --id "$CONTRACT_ID" \
  --source "$STELLAR_IDENTITY" \
  --rpc-url "$STELLAR_MAINNET_RPC_URL" \
  --network-passphrase "Public Global Stellar Network ; September 2015" \
  -- initialize \
  --admin "$ADMIN" \
  --usdc "$USDC" \
  --min_stake "$MIN_STAKE" \
  --max_stake "$MAX_STAKE" \
  --k_factor "$K_FACTOR"

echo "Initialized CheckersGame on mainnet"
echo "CONTRACT_ID=$CONTRACT_ID"
