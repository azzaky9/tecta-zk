# Tecta — Confidential Payroll Settlement on Stellar

**A Zero-Knowledge payroll settlement layer built natively on Stellar/Soroban.**
HR disburses salaries without ever putting plaintext payroll data on a server or a public ledger; employees claim privately, without needing to hold XLM first.

### Demo Video

[![Watch the Tecta demo](https://img.youtube.com/vi/2O9Txo_X0gg/maxresdefault.jpg)](https://youtu.be/2O9Txo_X0gg)

---

## The Problem

Payroll today forces a bad choice between two failure modes:

1. **The Web2 honeypot.** Traditional payroll systems centralize names, salaries, and bank details in one database. A single breach exposes every employee's compensation and personal data at once — the data doesn't need to be stolen piecemeal, it's all sitting in one place.
2. **The public ledger flaw.** Moving payroll to a plain public blockchain to cut out intermediaries just trades one leak for another: every disbursement amount and recipient is now permanently, publicly readable. Competitors can chain-analyze exact salaries and use it for targeted talent poaching.

Tecta's premise: don't centralize the data, and don't publish it either. Prove the payroll math is correct without revealing the math's inputs.

---

## The Solution

Instead of sending payroll data to a server or a chain, Tecta sends a **cryptographic proof** that a payment is valid — the underlying salary, identity, and payment history never appear in plaintext anywhere durable.

- **HR** commits to a batch of salaries as Poseidon hash **commitments**, folded into a Merkle root. Only the root and the total transfer amount are ever visible on-chain — never a name-to-salary mapping.
- **Employees** claim by proving, in zero knowledge, that they know a secret matching one of those commitments — without revealing which one, or what it's for.
- **Soroban contracts** verify the proof cryptographically and release funds, without ever decrypting or reading the salary data themselves.

---

## Highlight: Poseidon Hashing as the Privacy Primitive

Every commitment and nullifier in this system is a **Poseidon hash** over the BN254 scalar field — the same arithmetic-friendly hash the Noir circuit and the UltraHonk verifier both speak natively, which is what makes the whole proof cheap enough to verify on-chain.

```
public_key  = Poseidon(secret_key)
commitment  = Poseidon(amount, public_key, salt)
nullifier   = Poseidon(secret_key, salt)
```

- **`commitment`** is the only thing HR ever writes on-chain (folded into the batch's Merkle root via `disburse_batch`). It reveals nothing about `amount`, `secret_key`, or `salt` individually — it's a one-way binding of all three.
- **`nullifier`** is what gets marked "spent" in the contract's storage on a successful `claim()`. Because it's derived from `secret_key` and `salt` (not from the commitment or the recipient), an observer watching nullifiers being spent on-chain cannot link them back to a specific commitment or salary amount — but the contract can still reject a second claim against the same secret.
- The Noir circuit (`circuits/src/main.nr`) recomputes both hashes from the private witness, walks an **8-level binary Merkle tree** (256-leaf capacity per batch) to prove the commitment is a real member of HR's disbursement, and only then releases a valid proof. All of this happens against the exact same Poseidon parameters on both sides (`poseidon-lite` in the frontend, `dep::poseidon` in the circuit) — they have to match bit-for-bit or the on-chain UltraHonk verifier rejects the proof.

This is the actual privacy mechanism, not an approximation of one — the contract's `claim()` function has **no visibility into who is claiming or how much**, it only checks: *is this root real, is this nullifier unspent, does this proof verify.*

---

## Highlight: Gasless Employee Claims

The single biggest UX blocker in Web3 payroll is forcing a brand-new employee to somehow acquire XLM *before* they can receive their first paycheck. Tecta removes that step entirely.

**How it actually works:** the `claim()` function on the payroll contract never calls `recipient.require_auth()` — the ZK proof and the nullifier check are the *only* authorization gate. That means the transaction that calls `claim()` doesn't need to be signed by the recipient at all; who submits and pays for it is cryptographically irrelevant to who receives the funds.

Tecta exploits that directly: a dedicated **sponsor wallet** (funded, held server-side, never exposed to the browser) is the transaction source and fee-payer for every `claim()` call. The employee's wallet is passed purely as an *argument* — an address to send funds to — never as a signer.

```
employee proves ownership  →  sponsor wallet signs + pays fee  →  claim() executes  →  funds land in employee's wallet
```

This means an employee can generate a wallet client-side, with **zero XLM, zero prior on-chain history**, and receive their salary on the very first transaction that account is ever part of.

> **Why this isn't literal CAP-15 fee-bump.** Stellar's native fee-bump transactions (CAP-15) let a third party pay the fee for someone else's *already-signed* transaction — but the inner transaction's source account still has to exist on-ledger to have a sequence number in the first place. A wallet that has *never* held XLM has no sequence number, so a true fee-bump can't wrap a transaction from it. Since this contract's auth model doesn't require the recipient's signature at all, the sponsor-as-sole-signer approach achieves the same "employee pays nothing" outcome, and additionally covers the zero-XLM-forever case that fee-bump alone cannot.

---

## Architecture

```mermaid
flowchart TB
    subgraph HR_SIDE["HR / Employer"]
        A1["Enter employees + salaries<br/>(human-readable amounts)"]
        A2["Compute Poseidon commitments<br/>+ 8-level Merkle root (client-side)"]
    end

    subgraph EMP_SIDE["Employee — Public /claim page"]
        E1["Open private claim link<br/>(root, secret_key, salt, sibling path)"]
        E2["Connect wallet, or generate a<br/>fresh BN254-compatible wallet"]
        E3["Request ZK proof for this claim"]
    end

    subgraph PROVER["Proving Service (Next.js API route)"]
        P1["nargo execute → witness"]
        P2["bb prove --scheme ultra_honk<br/>→ UltraHonk proof (proof + public inputs)"]
    end

    subgraph SPONSOR["Sponsor Relayer"]
        S1["Signs + pays fee<br/>(employee never signs, never pays)"]
    end

    subgraph SOROBAN["Soroban Contracts (Stellar)"]
        C1["ShieldedPayroll.disburse_batch<br/>(hr.require_auth)"]
        C2["ShieldedPayroll.claim<br/>(no recipient auth required)"]
        C3["UltraHonkVerifier.verify<br/>(cross-contract call)"]
        C4["SEP-41 Token (SAC)<br/>transfer"]
        C5[("Root History +<br/>Spent Nullifiers")]
    end

    A1 --> A2 -->|"total_amount, new_root"| C1
    C1 -->|append root| C5
    C1 -->|"pull funds from HR"| C4

    E1 --> E2 --> E3
    E3 -->|"private inputs"| P1 --> P2
    P2 -->|"proof bytes"| E3
    E3 -->|"root, nullifier, recipient, amount, proof"| S1
    S1 -->|"submit + sign"| C2
    C2 -->|"root must exist"| C5
    C2 -->|"nullifier must be unspent"| C5
    C2 -->|"verify(proof, public_inputs)"| C3
    C3 -->|"✓ valid"| C2
    C2 -->|"transfer to recipient"| C4
```

**Claim proof public inputs** (bound cryptographically into the proof, so they can't be swapped after the fact): `root`, `nullifier`, `recipient` (raw 32-byte address, embedded as a field element), `amount`. Soroban reconstructs the exact same public-input byte layout on-chain before calling the verifier, so the proof is only valid for *this* root, *this* nullifier, *this* recipient, and *this* amount — nothing else.

---

## Technology Stack

- **ZK Circuit** — [Noir](https://noir-lang.org/) (`nargo` 1.0.0-beta.9). Defines the claim-eligibility logic: commitment reconstruction, Merkle membership, nullifier derivation.
- **Proving Backend** — [Barretenberg](https://github.com/AztecProtocol/aztec-packages) (`bb` 0.87.0). Generates UltraHonk proofs (keccak oracle hash, non-ZK flavor) from the compiled circuit + witness.
- **On-chain Verifier** — [rs-soroban-ultrahonk](https://github.com/NethermindEth/rs-soroban-ultrahonk). Native Rust/Soroban port of Barretenberg's UltraHonk verifier — runs the actual pairing checks on-chain.
- **Smart Contracts** — Rust + Soroban SDK. `ShieldedPayroll` (treasury, batch disbursement, claims) and `Verifier` (wraps the UltraHonk verifier).
- **Hashing** — Poseidon (bn254): `dep::poseidon` in Noir, `poseidon-lite` in JS. Used for commitments and nullifiers; the arithmetic-circuit-friendly hash both sides speak.
- **Chain** — Stellar / Soroban (testnet). Settlement layer — SEP-41 token transfers, transaction submission, root/nullifier storage.
- **Frontend** — Next.js (App Router), TypeScript, `@stellar/stellar-sdk`. HR dashboard, public gasless claim page, server-side proving API route.
- **Wallet UX** — `@creit.tech/stellar-wallets-kit`. Optional wallet connect for HR and employees who prefer their own wallet.

---

## Key Design Decisions

- **Any-token treasury.** The contract's treasury token is resolved dynamically (`token()` storage + `decimals()` call), so the same contract works for native XLM today and a SEP-41 stablecoin like USDC tomorrow with zero contract changes. The frontend always works in human-readable amounts and scales to raw on-chain units at the boundary.
- **Root history, not a single root.** `disburse_batch` appends to a bounded history (last 100 roots) rather than overwriting a single current root — so employees from an earlier batch can still claim even after a later batch has been disbursed.
- **Nullifiers, not spent-flags on commitments.** Marking `nullifier` (not `commitment`) as spent means the contract never has to look up *which* commitment a claim corresponds to — it only has to know this exact secret has never claimed before.
- **BN254 address constraint.** The recipient's raw ed25519 public key is embedded directly as a field element in the circuit's public inputs, which means it must be numerically smaller than the BN254 scalar field modulus (~254 bits vs. a full 256-bit key). In practice this means roughly 1 in 5 Stellar addresses are usable as claim recipients out of the box — a client-side keypair generator (loop `Keypair.random()` until it fits) makes this a non-issue for anyone claiming through the public page.

## Known Limitations / Roadmap

- **Selective disclosure (view keys).** Not yet implemented. The intended design: HR could derive a viewing key that lets an auditor or regulator decrypt a specific batch's plaintext salary data off-chain, without that capability being available to anyone else — compliance without giving competitors visibility. Currently, decrypting a batch requires the original commitment secrets HR generated it with.
- **Proving is currently server-side**, not in-browser. The proof generation API route shells out to the `nargo`/`bb` CLI toolchain rather than running Barretenberg's WASM build in a browser WebWorker. The privacy property still holds — inputs are never persisted, only used for a single stateless proof computation — but a fully client-side prover remains future work.
- **Toolchain is version-pinned** (`nargo` 1.0.0-beta.9, `bb` 0.87.0) to match the deployed verifier's expected proof/VK byte format; this is documented in `resolve.md` after a real incident where a toolchain upgrade silently broke on-chain verification.
