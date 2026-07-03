# Resolution Report: `Error(Contract, #3)` on ZK Payroll Claim

**Date resolved:** 2026-07-02
**Affected system:** Tecta Shielded Payroll — Noir/UltraHonk ZK payroll on Stellar Soroban (testnet)
**Symptom:** Proof generation succeeded in the frontend, but every `claim` transaction failed on-chain with `Error(Contract, #3)`.

---

## TL;DR

**The smart contracts were never broken.** The on-chain verifier only accepts UltraHonk proofs in the exact wire format produced by **Barretenberg `bb` 0.87.0** with circuits compiled by **Noir `nargo` 1.0.0-beta.9**. During debugging, the local toolchain drifted (`noirup` and `bbup` upgrades/downgrades), so the frontend silently started producing proofs in a *newer, incompatible wire format*. The verifier could not parse them and returned `VerificationFailed` (#3). Restoring the pinned toolchain fixed everything — no contract redeployment was needed.

A secondary, unrelated confusion: claims that *did* succeed later appeared to "not arrive" because amounts were interpreted as raw stroops (`1000` = 0.0001 XLM), invisible in wallet UIs. This was fixed separately with human-readable amount scaling.

---

## 1. System architecture (what talks to what)

```
┌─────────────────┐   Prover.toml    ┌──────────────┐  witness.gz  ┌─────────────┐
│ Next.js frontend │ ───────────────► │ nargo execute │ ───────────► │  bb prove    │
│ /api/generate-   │                  │ (Noir CLI)    │              │ (Barretenberg│
│  proof route     │                  └──────────────┘              │  CLI)        │
└─────────────────┘                                                 └──────┬──────┘
                                                                            │ proof (bytes)
                                                                            ▼
┌──────────────────┐    claim(root, nullifier, recipient, amount, proof)
│ Stellar wallet   │ ──────────────────────────────────────────────────────►
└──────────────────┘                                                        │
                        ┌───────────────────────────┐   verify(proof,      ▼
                        │ ShieldedPayroll contract  │   public_inputs)  ┌────────────────────┐
                        │ CAFRROTQ… (payroll)       │ ────────────────► │ UltraHonk verifier │
                        │ - checks root history     │                   │ CABPT2QO… (stores  │
                        │ - checks nullifier unused │                   │  VK, parses proof) │
                        │ - rebuilds public inputs  │                   └────────────────────┘
                        └───────────────────────────┘
```

- **Circuit** (`circuits/src/main.nr`): proves membership of a salary commitment in an 8-level Poseidon Merkle tree, recomputes the nullifier, binds the recipient address into the proof.
- **Verifier contract**: a thin Soroban wrapper around [NethermindEth/rs-soroban-ultrahonk](https://github.com/NethermindEth/rs-soroban-ultrahonk) (rev `661db07`), a Rust port of Barretenberg's native UltraHonk verifier. It stores the verification key (VK) in instance storage and parses the raw proof bytes.
- **Payroll contract**: reconstructs the 4 public inputs (`root ‖ nullifier ‖ recipient_raw_ed25519 ‖ amount_be32`, 128 bytes) from the claim arguments and delegates verification cross-contract.

The error code came from the **verifier**, not the payroll contract:

```rust
pub enum VerifierError {
    InvalidProofLength = 1,
    InvalidPublicInputCount = 2,
    VerificationFailed = 3,   // ← this one
    VkNotSet = 4,
    ...
}
```

---

## 2. Root cause: proof wire-format mismatch from toolchain drift

### 2.1 The format contract nobody wrote down

The verifier crate is a 1:1 port of Barretenberg's verifier **at a specific version**. Its own provenance document ([`VERIFIER_PROVENANCE.md`](https://github.com/NethermindEth/rs-soroban-ultrahonk/blob/main/crates/ultrahonk-soroban-verifier/VERIFIER_PROVENANCE.md)) pins it to the BB `v0.82.x–0.87.x` UltraHonk flavor:

| Constant | Value | Meaning |
|---|---|---|
| `PROOF_FIELDS` | 456 | proof must be exactly 456 × 32 = **14 592 bytes** |
| `CONST_PROOF_SIZE_LOG_N` | 28 | padded sumcheck rounds |
| Flavor | non-ZK, keccak transcript | deterministic proofs, EVM-style transcript |

The README of the crate states the supported toolchain explicitly:

> This project uses **Noir `1.0.0-beta.9`** and **Barretenberg `0.87.0`**.

Barretenberg's proof/VK serialization is **not stable across versions**. Measured during this investigation:

| bb version | proof size | VK size | artifact format read | crate-compatible? |
|---|---|---|---|---|
| 0.82.2 | 14 212 (publics embedded) | — | bincode | ❌ old layout |
| 0.84.0 | 14 080 | — | bincode | ❌ |
| **0.87.0** | **14 592** | **1 760** | **bincode ACIR/witness** | ✅ |
| 1.x – 4.x | (rejects inputs) | — | msgpack | ❌ |
| 5.0.0-nightly.20260522 | 8 000 | 1 888 | msgpack | ❌ |

The deployed verifier stores a **1 760-byte VK** and expects **14 592-byte proofs** — the bb 0.87.0 format. Anything else fails to parse/verify → error #3.

### 2.2 What actually drifted

The working setup (late June) was:

- `nargo` 1.0.0-beta.9-era compilation semantics → bincode ACIR + bincode witness (`circuits/target/bytecode.gz`)
- `~/.bb/bb` = 0.87.0 → 14 592-byte keccak proofs, 1 760-byte VK

Then, during debugging (traced via shell history and file mtimes):

1. **Jun 27** — `noirup` upgraded nargo to `1.0.0-beta.22` (later a nightly build). Noir switched its artifact serialization from **bincode to msgpack** around this version range ([noir-lang/noir](https://github.com/noir-lang/noir) serialization change; see msgpack format markers `0x02/0x03` in artifacts). New witnesses could no longer be read by bb 0.87 (`Length is too large` = bincode deserializer choking on msgpack bytes).
2. **Jun 27** — `@aztec/bb.js@5.0.0-nightly.20260522` was installed in the frontend, matching the [bbup version map](https://raw.githubusercontent.com/AztecProtocol/aztec-packages/next/barretenberg/bbup/bb-versions.json) for noir beta.22. bb 5.x produces **8 000-byte proofs** (the newer, smaller ZK-SNARK layout) — the on-chain verifier cannot parse these at all.
3. **Jul 2, 12:51** — `~/.bb/bb` was replaced with **bb 0.47.1** (a July-2024 build, presumably from a plain `bbup` run). This version predates the unified `bb prove --scheme ultra_honk` CLI entirely, so from this point proof generation was broken in yet another way.

So depending on the moment, the frontend was producing either **8 000-byte bb-5.0-format proofs** or failing outright — and the on-chain verifier, hard-locked to the 0.87.0 format, answered every attempt with `VerificationFailed` (#3). The frontend "proof generated successfully ✅" message only meant *a* proof was produced, not that it was in the format the chain expects.

### 2.3 The `jq` twist

One more trap discovered along the way: **bb 0.87.0 shells out to the `jq` binary** to extract the base64 bytecode field when given a `.json` circuit artifact (`-b target/circuits.json`). `jq` was not installed system-wide — the repo contains a Python mock at `tecta-wasm/tools/jq` that was evidently on `PATH` in the original working sessions. Without it, bb failed with the deeply misleading:

```
sh: 1: jq: not found
gzip: stdin: unexpected end of file
Input is not large enough
```

This made bb 0.87 *look* broken during earlier debugging, which likely motivated the version churn that caused the real breakage. (The `-b circuits/target/bytecode.gz` path used by the API route does not need jq.)

### 2.4 Why the contracts were provably innocent

Verification steps performed before touching anything on-chain:

1. The deployed verifier's stored VK was fetched via `getLedgerEntries` and compared byte-for-byte with the local `target/vk/vk` → **identical**.
2. The deployed verifier wasm hash matched the local build exactly.
3. The reference proof from Jun 26 (`proofs/proof.bin/`) still verified both through the Rust crate test and `bb 0.87 verify` → the on-chain verification path was intact.
4. After recompiling the circuit with nargo **1.0.0-beta.9** (poseidon lib pinned `v0.3.0 → v0.2.0`, two beta.9 syntax fixes), `bb 0.87.0 write_vk` reproduced the **deployed VK byte-for-byte** — proving the original toolchain identity and that no redeploy was needed.
5. A freshly generated proof was then verified three ways: `bb verify` ✅ → Rust crate unit test ✅ → **on-chain simulation** ✅ → real claim transaction ✅.

Final proof of resolution (Stellar testnet):

- Disburse: [`aa5ddc7e…`](https://stellar.expert/explorer/testnet/tx/aa5ddc7ebad3ccaee460d052c851e4457078e5a9ac1d487ca9ad284dff7cd66d) / Claim: [`bef4c0ac…`](https://stellar.expert/explorer/testnet/tx/bef4c0acf3eca7edee95613282d9aaf9baca17441faf364c16720255140c5322) (older deployment `CDZS3AZE…`)
- Disburse: [`292af106…`](https://stellar.expert/explorer/testnet/tx/292af1061c8331661a8f3ac2a85bee010fecfc3b2cfe2a0d9684098352a72f7d) / Claim: [`0224e581…`](https://stellar.expert/explorer/testnet/tx/0224e581f21ef9a8d449d883662f0d7656e08dfe948e351f3bf1be338b556cc5) (frontend deployment `CAFRROTQ…`)

---

## 3. Secondary issue: "claim succeeded but I received nothing"

After the format fix, claims succeeded (nullifiers marked spent on-chain) but the recipient balance "didn't move". Cause: **decimals**.

- The payroll token is the native XLM Stellar Asset Contract (`CDLZFC3S…`, symbol `native`, **7 decimals**).
- Contract amounts are raw units (stroops). A payroll entry of `amount: 1000` = 1 000 stroops = **0.0001000 XLM** — real, verifiable on-chain (e.g. tx [`50a6c099…`](https://stellar.expert/explorer/testnet/tx/50a6c099e526420be5fb460019ba7d7a49d07be60b85beacb654de63dadc2f00) shows `account_credited … 0.0001000 native`), but rounded to zero in wallet UIs.

**Fix:** the frontend now works in human-readable amounts and scales to raw units at the SDK boundary:

- `getTokenDecimals()` reads the token address out of the payroll contract's storage and queries the token's `decimals()` — so switching the treasury to USDC (or any Soroban token) later requires no frontend change.
- `toRawAmount("2.5", 7) → 25_000_000n` is applied consistently on **both** the disburse side (commitment hashing + total transfer) and the claim side (proof witness + claim argument). Consistency is mandatory: the amount is baked into the Poseidon commitment `H(amount, H(secret), salt)`, so both sides must hash the identical raw value.

Verified live: 2.5 XLM claim, recipient balance `9999.86 → 10002.33` (tx [`450d95d4…`](https://stellar.expert/explorer/testnet/tx/450d95d4848966d7627986802b8522fc1627a31cd34902aa90104e93e4c8a664)).

> ⚠️ Payroll batches disbursed *before* this change used raw-unit amounts; their commitments cannot be reproduced by the new UI. Create fresh batches.

---

## 4. The pinned toolchain (do not drift)

| Tool | Version | Install |
|---|---|---|
| Noir CLI | `1.0.0-beta.9` | `noirup --version 1.0.0-beta.9` |
| Barretenberg CLI | `0.87.0` | `bbup -v 0.87.0` |
| poseidon (Noir lib) | `v0.2.0` | pinned in `circuits/Nargo.toml` |
| Verifier crate | rev `661db07` | pinned in `contracts/verifier/Cargo.toml` |

Rules:

1. **Never run bare `noirup` or `bbup`** in this project — they install the latest pair, which breaks the wire format.
2. If #3 ever comes back, check `nargo --version` and `~/.bb/bb --version` **first**.
3. Regression check any time: `npx tsx scripts/e2e_full_flow.mts` (in `tecta/`) runs disburse → prove → claim against testnet.
4. Upgrading the toolchain for real requires regenerating the VK, **redeploying the verifier** with the new VK, and confirming the verifier crate supports the new proof layout (as of rev `661db07`, it does not support bb ≥ 1.x formats).

---

## 5. References

- [NethermindEth/rs-soroban-ultrahonk](https://github.com/NethermindEth/rs-soroban-ultrahonk) — the on-chain UltraHonk verifier; see `crates/ultrahonk-soroban-verifier/VERIFIER_PROVENANCE.md` for the exact BB constants (456 proof fields, keccak transcript, non-ZK flavor).
- [AztecProtocol barretenberg](https://github.com/AztecProtocol/aztec-packages/tree/master/barretenberg) — `bb` releases; proof/VK serialization changes between versions.
- [bbup version map](https://raw.githubusercontent.com/AztecProtocol/aztec-packages/next/barretenberg/bbup/bb-versions.json) — official noir ↔ bb pairing (note: beta.9 ↔ 0.87.0, beta.22 ↔ 5.0.0-nightly).
- [noir-lang/noir](https://github.com/noir-lang/noir) — nargo releases; ACIR/witness serialization moved from bincode to msgpack in later betas.
- [Stellar Soroban docs — errors](https://developers.stellar.org/docs/learn/fundamentals/contract-development/errors-and-debugging) — how `Error(Contract, #N)` maps to `contracterror` enums.
- [Stellar Asset Contract](https://developers.stellar.org/docs/tokens/stellar-asset-contract) — native XLM SAC, 7-decimal raw units.
- Contracts (testnet): payroll `CAFRROTQNRVUQO6XBH4QFH57QAALGQXK336GV2BZR6HEITNLKWJSHLX3`, verifier `CABPT2QO54HVAH5VWTLT3QZ3VXWNK2ZY6J2VZUK42SZHWXSWZO2ODPTK`, token `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`.

---

## Appendix: debugging timeline (how the cause was found)

1. Decoded error: #3 in the **verifier's** enum = `VerificationFailed` (payroll's #3 is `NotAuthorized` — different contract, different meaning).
2. Compared deployed VK & verifier wasm with local artifacts → identical → contracts ruled out.
3. Reproduced the frontend's exact proving commands → bb failed (`Length is too large`) → discovered `~/.bb/bb` was 0.47.1 from 2024.
4. Bisected bb versions (0.82.2 → 5.0-nightly) by proof size and byte-level diffs against the last known-good proof; every candidate either rejected the msgpack inputs or produced an incompatible layout.
5. `bb write_vk` with 0.87.0 reproduced the deployed 1 760-byte VK **byte-for-byte** from the repo's bincode bytecode → identified 0.87.0 as the original prover.
6. bb 0.87 still couldn't read the new msgpack witnesses → recompiled the circuit with nargo 1.0.0-beta.9 (bincode era, per the verifier crate's README) → VK still byte-identical → witness + proof pipeline restored.
7. Uncovered the `jq` dependency of bb 0.87's JSON-artifact path (mock shim in `tools/jq`) that had masked the working configuration earlier.
8. Verified fresh proof: bb verify → crate unit test → on-chain simulation → live claims. All green.
