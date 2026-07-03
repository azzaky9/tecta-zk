# Tecta — Demo Video Script

**Runtime target:** ~2:00–2:30
**Format:** Screen recording + voiceover. No talking head required.
**Goal:** Show the full loop — HR disburses privately, employee claims with zero setup, funds move on-chain, nobody but the employee ever sees the amount.

---

## Scene 1 — Landing Page (0:00–0:15)

**Visual:** Land on `/`. Let the flickering-grid background animate for a beat before scrolling. Slow scroll through Hero → Core Capabilities cards → Architecture diagram. Pause ~1s on the "Gasless Employee Claims" and "Zero-Knowledge Proofs" cards.

**Voiceover:**
> "Tecta is a confidential payroll settlement layer built on Stellar. Every disbursement is shielded with zero-knowledge proofs — and employees can claim their salary without ever needing to fund a wallet first."

**On-screen action:** Cursor hovers "Launch Dashboard" (StarBorder glare button) for a beat before clicking.

---

## Scene 2 — HR Disburses a Batch (0:15–0:45)

**Visual:** Land on `/dashboard`. Quick glance at Overview (real on-chain treasury balance, batches disbursed, latest Merkle root — call out that these are live reads, not mock data). Click into **Disbursements**.

**Driver.js tour fires automatically** (first visit) — let it play through its 4 steps on screen:
1. Payroll Batch list
2. Add an Employee form
3. Review Before Sending summary
4. Disburse the Batch button

**Voiceover:**
> "HR opens Disbursements for the first time and gets a guided walkthrough automatically. Add employees, set their salary — everything's entered in plain, human-readable numbers, no stroops or raw units."

**On-screen action:** Type in 2–3 employee names + amounts (e.g. "Gale, 100"; "Donte, 100"). Click **Initialize Disburse**. Show wallet signature prompt → status bar walking through Generating → Signing → Submitting → Success.

**Voiceover (as it submits):**
> "One transaction. Commitments for every employee go into a Merkle tree on-chain — the amounts themselves stay hidden behind zero-knowledge commitments."

---

## Scene 3 — HR Sends the Private Claim Link (0:45–1:00)

**Visual:** Secrets modal appears after a successful disburse — show the "Copy Entire Batch JSON" action, then cut to a mocked email/Slack message ("Hey Gale, here's your payment link 👇") with a claim URL pasted in.

**Voiceover:**
> "HR sends each employee a private claim link — through email, Slack, whatever invoice tool they already use. The link carries everything needed to prove ownership of that salary. Nobody else can use it, and nobody else can see the amount."

**On-screen action:** Click the link as if you're the employee now — cut/transition to the `/claim` page loading.

---

## Scene 4 — Employee Claims, No Wallet Required (1:00–1:40)

**Visual:** Public `/claim` page loads — animated background, flat card, Tecta logo, amount + token icon (XLM), "Hi Gale, your salary is ready."

**Voiceover:**
> "This is the moment that matters. Gale has never used this app before — no wallet, no XLM, nothing. Watch."

**On-screen action:**
1. Click **"Generate one"** — a compatible Stellar wallet is created client-side in under a second, secret key shown with a copy button.
2. Click **Claim Salary**.
3. Stepper modal opens: **Generate Proof** (spinner, ~10–15s — real ZK proving, don't cut this, let it feel real) → **Submit** → **Done**, all steps checked green.
4. Transaction hash appears inside the modal, clickable.

**Voiceover (over the stepper):**
> "The proof is generated right here in the browser — proving Gale owns this claim without revealing her identity or salary to anyone watching the chain. And notice: no wallet popup, no signature request, no gas fee paid by Gale. Tecta sponsors the transaction so a completely fresh, zero-balance wallet can still receive funds."

**Voiceover (on success):**
> "Done. That's the gasless claim — the single biggest unlock for onboarding non-crypto-native employees."

---

## Scene 5 — Proof on Chain (1:40–2:15)

**Visual:** Click the transaction hash link inside the modal → opens stellar.expert testnet explorer in a new tab. Show the transfer operation, the destination address, the XLM amount received.

**Voiceover:**
> "Click through to Stellar's public explorer and you'll see it: funds moved, on-chain, verifiable by anyone. What you *won't* see is Gale's name, her employer relationship, or any link back to the original payroll batch. The chain proves the payment happened — it just can't tell you who Gale is."

**On-screen action:** Cut back to the wallet balance (or the dashboard's Treasury Balance card ticking down) to visually confirm funds actually moved.

**Voiceover (closing line):**
> "Private by default. Verifiable by design. That's Tecta."

**End card:** Tecta logo, tagline, "Powered by Zero-Knowledge Proofs on Stellar."

---

## B-roll / cutaway shots to grab separately (optional, if time allows)
- Close-up of the "Powered by Tecta" watermark on the claim card.
- Dashboard sidebar highlighting active nav state as you click between Overview/Disbursements.
- The `stellar.expert` tx page scrolled to show the operation details clearly.

## Notes for editor
- Don't speed up the proof-generation step (Scene 4, step 3) — the ~10–15s wait *is* the point; it's real cryptography running client-side, not a mocked spinner.
- Keep the stepper modal's checkmarks visible for at least 2 full seconds before cutting away — that's the "wait, it's actually done?" beat.
- If recording a fresh run, generate a new claim link first via `scripts/make_example_claim_link.mts` (each link is single-use — the nullifier gets marked spent after a successful claim).
