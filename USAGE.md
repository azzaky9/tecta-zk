# Tecta ZK Contracts — Step-by-Step Usage Guide

This walks through the full lifecycle on Stellar testnet: create funded identities, build and deploy both contracts, initialize the treasury, disburse a batch, generate a real ZK proof, and claim it. Every command is copy-pasteable.

Prerequisites (toolchain pin, why it matters) are covered in [`README.md`](./README.md) — read that first if you haven't set up `nargo`/`bb` yet.

---

## Step 1 — Create and fund identities

You need two identities: **HR** (the treasury admin) and at least one **employee** (only needed if you want a self-signed claim instead of the gasless/sponsored path — see Step 8).

```bash
# HR / admin identity
stellar keys generate hr --network testnet
stellar keys fund hr --network testnet

# Optional: a second identity to act as employee (self-signed claim only)
stellar keys generate employee --network testnet
stellar keys fund employee --network testnet
```

`stellar keys fund` calls Stellar's testnet Friendbot for you. If you ever need to fund an address directly (e.g. a freshly generated keypair from the frontend):

```bash
curl "https://friendbot.stellar.org/?addr=<PUBLIC_KEY>"
```

Check balances anytime:

```bash
stellar keys address hr
stellar contract invoke --id <TOKEN_CONTRACT_ID> --source hr --network testnet -- balance --id $(stellar keys address hr)
```

---

## Step 2 — Build the circuit, verifier, and payroll contract

```bash
# Noir circuit + verification key + verifier contract wasm
stellar-zk build --profile stellar-production

# Payroll treasury contract wasm
cargo build --target wasm32v1-none --release
```

Confirm what got built:

```bash
ls target/vk/vk
ls contracts/verifier/target/wasm32-unknown-unknown/release/ultrahonk_verifier.wasm
ls target/wasm32v1-none/release/shielded_payroll.wasm
```

---

## Step 3 — Deploy both contracts

```bash
# Verifier — constructor takes the verification key as raw bytes
stellar contract deploy \
  --wasm contracts/verifier/target/wasm32-unknown-unknown/release/ultrahonk_verifier.wasm \
  --source hr \
  --network testnet \
  -- \
  --vk_bytes-file-path target/vk/vk
```

Copy the printed contract ID — that's your `VERIFIER_ID`.

```bash
# Payroll treasury
stellar contract deploy \
  --wasm target/wasm32v1-none/release/shielded_payroll.wasm \
  --source hr \
  --network testnet
```

Copy this one too — that's your `PAYROLL_ID`.

> A token contract is also required (Step 4). For testing, the native XLM Stellar Asset Contract works out of the box — get its address with:
> ```bash
> stellar contract id asset --asset native --network testnet
> ```

---

## Step 4 — Initialize the payroll contract

```bash
stellar contract invoke \
  --id <PAYROLL_ID> \
  --source hr \
  --network testnet \
  -- \
  initialize \
  --admin $(stellar keys address hr) \
  --token <TOKEN_CONTRACT_ID> \
  --verifier <VERIFIER_ID>
```

This sets the admin (only this address can call `disburse_batch`), the treasury token, and the verifier to cross-call during claims. It also seeds the root history with a default empty-tree root.

---

## Step 5 — Compute commitments and a Merkle root (off-chain)

The contract only ever sees a **Poseidon commitment** per employee and one **Merkle root** per batch — never plaintext salaries. These are computed off-chain, with the same Poseidon parameters the Noir circuit uses.

Minimal, runnable example (`npm i poseidon-lite` once, then run with `node`):

```js
// build-batch.mjs
import { poseidon1, poseidon2, poseidon3 } from "poseidon-lite";

function commitment(amount, secretKey, salt) {
  const pubKey = poseidon1([BigInt(secretKey)]);
  const c = poseidon3([BigInt(amount), pubKey, BigInt(salt)]);
  return "0x" + c.toString(16).padStart(64, "0");
}

function merkleRoot(commitments) {
  let layer = [...commitments];
  while (layer.length < 256) layer.push("0x" + "0".repeat(64));
  for (let level = 0; level < 8; level++) {
    const next = [];
    for (let i = 0; i < layer.length; i += 2) {
      const h = poseidon2([BigInt(layer[i]), BigInt(layer[i + 1])]);
      next.push("0x" + h.toString(16).padStart(64, "0"));
    }
    layer = next;
  }
  return layer[0];
}

const employees = [
  { name: "Gale", amount: 100, secretKey: "606770551", salt: "452896" },
];

const commitments = employees.map((e) => commitment(e.amount, e.secretKey, e.salt));
console.log("commitments:", commitments);
console.log("root:", merkleRoot(commitments));
```

```bash
node build-batch.mjs
```

> The frontend (`tecta` repo) does this exact computation client-side in `lib/payroll-sdk.ts` — reuse that if you're driving disbursements through the dashboard instead of the CLI.

---

## Step 6 — Disburse the batch

`total_amount` is in the token's raw base units (7 decimals for native XLM, so `100` XLM = `1000000000`). `new_root` is the hex string from Step 5, **without** the `0x` prefix.

```bash
stellar contract invoke \
  --id <PAYROLL_ID> \
  --source hr \
  --network testnet \
  -- \
  disburse_batch \
  --hr $(stellar keys address hr) \
  --total_amount 1000000000 \
  --new_root <ROOT_HEX_NO_0x_PREFIX>
```

This pulls `total_amount` from HR's wallet into the contract's treasury and appends `new_root` to the on-chain root history (capped at the last 100 roots).

Verify it landed:

```bash
stellar contract invoke --id <PAYROLL_ID> --source hr --network testnet -- get_roots
```

---

## Step 7 — Generate a ZK proof for a claim

Write a `Prover.toml` with this employee's private inputs plus the Merkle sibling path (the 8 hashes needed to walk from their leaf to the root — computed the same way as `merkleRoot` above, just returning intermediate siblings instead of the final root):

```toml
# Prover.toml
root = "0x...."          # from Step 5
nullifier = "0x...."      # poseidon2([secretKey, salt])
recipient = "0x...."      # recipient's raw 32-byte pubkey as a field element
amount = "100"
secret_key = "606770551"
salt = "452896"
index = "0"
hash_path = ["0x...", "0x...", "0x...", "0x...", "0x...", "0x...", "0x...", "0x..."]
```

```bash
nargo execute --package circuits --prover-name Prover witness
bb prove --scheme ultra_honk --oracle_hash keccak \
  -b circuits/target/bytecode.gz \
  -w circuits/target/witness.gz \
  -o .
```

This produces a `proof` file (binary, ~14.5KB with the pinned toolchain) in the output directory.

---

## Step 8 — Claim

Two ways to submit, depending on who pays the fee:

**A. Self-signed** (employee's own funded wallet):

```bash
stellar contract invoke \
  --id <PAYROLL_ID> \
  --source employee \
  --network testnet \
  -- \
  claim \
  --root <ROOT_HEX_NO_0x> \
  --nullifier <NULLIFIER_HEX_NO_0x> \
  --recipient $(stellar keys address employee) \
  --amount 1000000000 \
  --proof-file-path ./proof
```

**B. Gasless / sponsored** (recipient wallet needs zero XLM): the contract's `claim()` never calls `recipient.require_auth()` — only the proof and nullifier gate the payout — so *any* funded account can be the transaction source. In the `tecta` frontend this is exactly what `/api/claim-sponsored` does: a dedicated sponsor keypair signs and submits, with the employee's address passed purely as an argument. Same CLI call as above, just swap `--source employee` → `--source <sponsor-identity>` and `--recipient $(stellar keys address employee)` → any address you want funds sent to.

Verify the nullifier is now spent (a second claim attempt with the same proof will fail):

```bash
stellar contract invoke --id <PAYROLL_ID> --source hr --network testnet -- is_nullifier_spent --nullifier <NULLIFIER_HEX_NO_0x>
```

---

## Error reference

| Code | Name | Meaning |
|---|---|---|
| 1 | `NotInitialized` | Contract storage has no admin/token/verifier set — call `initialize` first |
| 2 | `AlreadyInitialized` | `initialize` called twice |
| 3 | `NotAuthorized` | `hr` param on `disburse_batch` doesn't match the stored admin |
| 4 | `NullifierAlreadyUsed` | This claim's nullifier was already spent — double-claim attempt |
| 5 | `InvalidProof` | Proof failed verification against the given public inputs |
| 6 | `InvalidMerkleRoot` | `root` isn't in the contract's root history — wrong root, or the batch was never disbursed |

**Not to be confused with:** the *verifier* contract's own `VerificationFailed` error is also numbered `#3` in its separate error enum — if you see `Error(Contract, #3)` on a `claim()` call (not `disburse_batch`), it's almost always this, not `NotAuthorized`. It's a proof/toolchain mismatch — see the "Toolchain is pinned" note in `README.md` and the full postmortem in `resolve.md`.

---

## Wiring this up to the frontend

Once deployed, point the `tecta` frontend at these contract IDs via its `.env`:

```
NEXT_PUBLIC_STELLAR_PAYROLL_ID=<PAYROLL_ID>
NEXT_PUBLIC_STELLAR_VERIFIER_ID=<VERIFIER_ID>
```

See the `tecta` repo's own README for the frontend-side integration (dashboard, public claim page, sponsor relayer setup).
