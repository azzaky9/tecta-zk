#![no_std]
use soroban_sdk::xdr::ToXdr;
use soroban_sdk::{
    contract, contracterror, contractimpl, panic_with_error, symbol_short, token, Address, Bytes,
    BytesN, Env, Symbol, Vec,
};

// Declare the cross-contract ZK Verifier Client
#[soroban_sdk::contractclient(name = "VerifierClient")]
pub trait Verifier {
    fn verify(env: Env, proof_blob: Bytes, public_inputs: Bytes, nullifier: BytesN<32>) -> bool;
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    NotInitialized = 1,
    AlreadyInitialized = 2,
    NotAuthorized = 3,
    NullifierAlreadyUsed = 4,
    InvalidProof = 5,
    InvalidMerkleRoot = 6,
}

// Storage keys
const ADMIN: Symbol = symbol_short!("admin");
const TOKEN: Symbol = symbol_short!("token");
const VERIFIER: Symbol = symbol_short!("verifier");
const ROOT_HISTORY: Symbol = symbol_short!("roots");
const SPENT_NULLIFIERS: Symbol = symbol_short!("nulls");

#[contract]
pub struct ShieldedPayroll;

#[contractimpl]
impl ShieldedPayroll {
    /// Initializes the shielded payroll treasury contract
    pub fn initialize(env: Env, admin: Address, token: Address, verifier: Address) {
        if env.storage().instance().has(&ADMIN) {
            panic_with_error!(&env, Error::AlreadyInitialized);
        }
        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&TOKEN, &token);
        env.storage().instance().set(&VERIFIER, &verifier);

        // Initialize history of valid Merkle roots with a default root (empty tree)
        let mut roots: Vec<Bytes> = Vec::new(&env);
        let default_root = Bytes::from_array(&env, &[0u8; 32]);
        roots.push_back(default_root);
        env.storage().instance().set(&ROOT_HISTORY, &roots);
    }

    /// HR disbursements: Deposit total payroll amount and add commitments to the tree
    /// On-chain, only the total amount and commitment hashes are visible.
    pub fn disburse_batch(env: Env, hr: Address, total_amount: i128, new_root: Bytes) {
        hr.require_auth();

        let admin: Address = env.storage().instance().get(&ADMIN).unwrap_or_else(|| {
            panic_with_error!(&env, Error::NotInitialized);
        });
        if hr != admin {
            panic_with_error!(&env, Error::NotAuthorized);
        }

        let token: Address = env.storage().instance().get(&TOKEN).unwrap();

        // 1. Pull the funds from HR wallet to this contract's treasury
        let token_client = token::Client::new(&env, &token);
        token_client.transfer(&hr, env.current_contract_address(), &total_amount);

        // 2. Append the off-chain computed Merkle Root to the history
        let mut roots: Vec<Bytes> = env.storage().instance().get(&ROOT_HISTORY).unwrap();

        roots.push_back(new_root);

        // Limit root history size to avoid bloating storage
        if roots.len() > 100 {
            roots.remove(0);
        }
        env.storage().instance().set(&ROOT_HISTORY, &roots);
    }

    /// Claim payroll: Employees privately claim their individual salary.
    /// Observers only see funds moving from this contract to `recipient`.
    pub fn claim(
        env: Env,
        root: Bytes,
        nullifier: Bytes,
        recipient: Address,
        amount: i128,
        proof: Bytes,
    ) {
        // 1. Verify the root is in our history of valid Merkle roots
        let roots: Vec<Bytes> = env
            .storage()
            .instance()
            .get(&ROOT_HISTORY)
            .unwrap_or_else(|| {
                panic_with_error!(&env, Error::NotInitialized);
            });

        let mut root_exists = false;
        for r in roots.iter() {
            if r == root {
                root_exists = true;
                break;
            }
        }
        if !root_exists {
            panic_with_error!(&env, Error::InvalidMerkleRoot);
        }

        // 2. Check if nullifier has already been spent
        let spent_key = (SPENT_NULLIFIERS, nullifier.clone());
        if env.storage().persistent().has(&spent_key) {
            panic_with_error!(&env, Error::NullifierAlreadyUsed);
        }

        // 3. Reconstruct public inputs flat Bytes to verify the ZK Proof.
        // Public inputs order: [root, nullifier, recipient_as_bytes, amount_as_bytes]
        let mut public_inputs = Bytes::new(&env);
        public_inputs.append(&root);
        public_inputs.append(&nullifier);

        // Extract raw 32-byte identifier from Address XDR dynamically
        let recipient_xdr = recipient.clone().to_xdr(&env);
        let recipient_bytes = if recipient_xdr.len() == 44 {
            recipient_xdr.slice(12..44) // Account address: skip ScVal, ScAddress, and AccountId discriminants
        } else {
            recipient_xdr.slice(8..40)  // Contract address: skip ScVal and ScAddress discriminants
        };
        public_inputs.append(&recipient_bytes);

        // Pad the i128 amount to 32 bytes (Field element)
        let mut amount_bytes = Bytes::new(&env);
        amount_bytes.append(&Bytes::from_array(&env, &[0u8; 16]));
        amount_bytes.append(&Bytes::from_array(&env, &amount.to_be_bytes()));
        public_inputs.append(&amount_bytes);

        let nullifier_n: BytesN<32> = nullifier.try_into().unwrap_or_else(|_| {
            panic_with_error!(&env, Error::InvalidProof);
        });

        // 4. Verify UltraHonk proof using the deployed Verifier contract
        let verifier: Address = env.storage().instance().get(&VERIFIER).unwrap();
        let verifier_client = VerifierClient::new(&env, &verifier);
        let is_valid = verifier_client.verify(&proof, &public_inputs, &nullifier_n);
        if !is_valid {
            panic_with_error!(&env, Error::InvalidProof);
        }

        // 5. Mark nullifier as spent permanently
        env.storage().persistent().set(&spent_key, &true);

        // 6. Transfer payroll amount to recipient (anonymous withdrawal)
        let token: Address = env.storage().instance().get(&TOKEN).unwrap();
        let token_client = token::Client::new(&env, &token);
        token_client.transfer(&env.current_contract_address(), &recipient, &amount);
    }

    /// Returns the history of valid Merkle roots
    pub fn get_roots(env: Env) -> Vec<Bytes> {
        env.storage()
            .instance()
            .get(&ROOT_HISTORY)
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Checks if a nullifier has already been spent
    pub fn is_nullifier_spent(env: Env, nullifier: Bytes) -> bool {
        let spent_key = (SPENT_NULLIFIERS, nullifier);
        env.storage().persistent().has(&spent_key)
    }
}

mod test;
