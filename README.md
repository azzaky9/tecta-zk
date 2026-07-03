# Shielded Payroll (Soroban ZK Treasury)

This project implements a Zero-Knowledge (ZK) shielded payroll disbursement system on Stellar/Soroban. HR can deposit a batch of salary commitments, and employees can privately claim their salary to a fresh, anonymous wallet using Noir/UltraHonk proofs.

> **Step-by-step usage guide** (identities, funding, deploy, invoke every function) → [`USAGE.md`](./USAGE.md)
> **Project architecture, Poseidon hashing, gasless claims explained** → [`PROJECT-DETAILS.md`](./PROJECT-DETAILS.md)

---

## Project Structure

This repository contains the unified codebase for both the Soroban contracts and the Noir ZK circuits:

```text
.
├── Cargo.toml               # Workspace configuration
├── stellar-zk.config.json   # ZK compilation configuration
├── circuits/                # Noir ZK circuit files (main.nr)
├── inputs/                  # Input JSON parameters for proving
├── target/                  # Compiled target artifacts (VK, WASM)
└── contracts/
    ├── shielded-payroll/    # Treasury disbursement contract
    └── verifier/            # Generated ZK Verifier contract
```

---

## Getting Started

### Prerequisites

Ensure you have the following installed in your environment:
- Rust toolchain (`stable` 1.84+)
- Stellar CLI
- Noir CLI (`nargo` v1.0.0-beta.9) — install: `noirup --version 1.0.0-beta.9`
- Barretenberg CLI (`bb` v0.87.0) — install: `bbup -v 0.87.0`

> **Toolchain is pinned.** The deployed on-chain verifier (VK + proof format) only accepts UltraHonk keccak proofs from **bb 0.87.0** with circuits compiled by **nargo 1.0.0-beta.9** (bincode ACIR/witness). Newer nargo/bb versions emit msgpack artifacts and a different proof format (8000-byte vs 14592-byte proofs, 1888-byte vs 1760-byte VK) which the verifier rejects with `Error(Contract, #3) VerificationFailed`.
- `stellar-zk` toolkit

---

## Compilation

### 1. Build ZK Circuit & Verifier Contract
To compile the Noir circuit, generate the cryptographic verification key, and build the verifier contract:
```bash
stellar-zk build
```
*For production/release compilation, run:*
```bash
stellar-zk build --profile stellar-production
```

This compiles:
1. Noir circuit -> `target/circuits.json`
2. Verifier contract WASM -> `contracts/verifier/target/wasm32-unknown-unknown/debug/ultrahonk_verifier.wasm`
3. Verification Key -> `target/vk/vk`

### 2. Build Shielded Payroll Contract
To build the main treasury contract:
```bash
cargo build --target wasm32v1-none --release
```

---

## Running Local Tests

Run the test suite (uses a mock verifier to validate treasury logic, double-spend checks, and root updates):
```bash
cargo test
```

---

## Deployment to Stellar Testnet

### 1. Deploy the ZK Verifier Contract
When deploying the verifier contract, you must initialize it with the raw bytes of the verification key (`vk`) using the `--vk_bytes-file-path` constructor argument:

```bash
stellar contract deploy \
  --wasm contracts/verifier/target/wasm32-unknown-unknown/release/ultrahonk_verifier.wasm \
  --source zac \
  --network testnet \
  -- \
  --vk_bytes-file-path target/vk/vk
```
*Note down the deployed `Verifier Contract ID` from the command output.*

### 2. Deploy the Shielded Payroll Contract
Deploy the main treasury contract:
```bash
stellar contract deploy \
  --wasm target/wasm32v1-none/release/shielded_payroll.wasm \
  --source zac \
  --network testnet
```
*Note down the deployed `Shielded Payroll Contract ID`.*

### 3. Initialize Shielded Payroll
Once both are deployed, initialize the treasury contract with the administrator address, target payment token (e.g., USDC), and the verifier address:

```bash
stellar contract invoke \
  --id <SHIELDED_PAYROLL_CONTRACT_ID> \
  --source zac \
  --network testnet \
  -- \
  initialize \
  --admin <ADMIN_ADDRESS> \
  --token <USDC_TOKEN_ADDRESS> \
  --verifier <VERIFIER_CONTRACT_ID>
```
