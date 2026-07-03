#![cfg(test)]

use super::*;
use soroban_sdk::{Env, Address, Bytes, Vec, token};
use soroban_sdk::testutils::Address as _; // Brings Address::generate trait method into scope

// Define a mock Verifier contract to simulate the external ZK verifier contract
#[contract]
pub struct MockVerifier;

#[contractimpl]
impl MockVerifier {
    pub fn verify(_env: Env, _proof_blob: Bytes, _public_inputs: Bytes, _nullifier: BytesN<32>) -> bool {
        true // Always returns true for mock testing
    }
}

#[test]
fn test_shielded_payroll_flow() {
    let env = Env::default();
    env.mock_all_auths();

    // 1. Generate test addresses
    let hr = Address::generate(&env);
    let employee = Address::generate(&env);

    // 2. Deploy built-in Stellar Asset Contract (SAC) token
    let token_contract = env.register_stellar_asset_contract_v2(hr.clone());
    let token_address = token_contract.address();
    let token_client = token::Client::new(&env, &token_address);
    let token_admin = token::StellarAssetClient::new(&env, &token_address);

    // Mint tokens to HR
    token_admin.mint(&hr, &100_000);
    assert_eq!(token_client.balance(&hr), 100_000);

    // 3. Register the Mock Verifier contract
    let verifier_address = env.register(MockVerifier, ());

    // 4. Register and initialize ShieldedPayroll contract
    let contract_address = env.register(ShieldedPayroll, ());
    let client = ShieldedPayrollClient::new(&env, &contract_address);
    client.initialize(&hr, &token_address, &verifier_address);

    // Verify initial Merkle roots history
    let roots = client.get_roots();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots.get(0).unwrap(), Bytes::from_array(&env, &[0u8; 32]));

    // 5. Perform batch disbursement (Deposit total payroll)
    let commitment_1 = Bytes::from_array(&env, &[1u8; 32]);
    let commitment_2 = Bytes::from_array(&env, &[2u8; 32]);

    let new_root = Bytes::from_array(&env, &[3u8; 32]);
    client.disburse_batch(&hr, &50_000, &new_root);

    // Verify balances after HR deposit
    assert_eq!(token_client.balance(&hr), 50_000);
    assert_eq!(token_client.balance(&contract_address), 50_000);

    // Verify new root was recorded
    let roots_after_deposit = client.get_roots();
    assert_eq!(roots_after_deposit.len(), 2);
    let latest_root = roots_after_deposit.get(1).unwrap();
    assert_ne!(latest_root, Bytes::from_array(&env, &[0u8; 32]));

    // 6. Employee claims their individual salary using a ZK proof
    let nullifier = Bytes::from_array(&env, &[9u8; 32]); // Unique mock nullifier
    let mock_proof = Bytes::from_array(&env, &[0u8; 64]);  // Mock proof data

    // Verify nullifier is not spent initially
    assert_eq!(client.is_nullifier_spent(&nullifier), false);

    // Employee claims 20_000 USDC to their address
    client.claim(&latest_root, &nullifier, &employee, &20_000, &mock_proof);

    // Verify balances after claim
    assert_eq!(token_client.balance(&employee), 20_000);
    assert_eq!(token_client.balance(&contract_address), 30_000);

    // Verify nullifier is marked as spent
    assert_eq!(client.is_nullifier_spent(&nullifier), true);
}

#[test]
#[should_panic]
fn test_double_spend_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let hr = Address::generate(&env);
    let employee = Address::generate(&env);

    let token_contract = env.register_stellar_asset_contract_v2(hr.clone());
    let token_address = token_contract.address();
    let _token_client = token::Client::new(&env, &token_address);
    let token_admin = token::StellarAssetClient::new(&env, &token_address);
    token_admin.mint(&hr, &100_000);

    let verifier_address = env.register(MockVerifier, ());

    let contract_address = env.register(ShieldedPayroll, ());
    let client = ShieldedPayrollClient::new(&env, &contract_address);
    client.initialize(&hr, &token_address, &verifier_address);

    let new_root = Bytes::from_array(&env, &[3u8; 32]);
    client.disburse_batch(&hr, &50_000, &new_root);

    let roots = client.get_roots();
    let latest_root = roots.get(1).unwrap();

    let nullifier = Bytes::from_array(&env, &[9u8; 32]);
    let mock_proof = Bytes::from_array(&env, &[0u8; 64]);

    // First claim succeeds
    client.claim(&latest_root, &nullifier, &employee, &20_000, &mock_proof);

    // Second claim with the same nullifier must fail/panic (preventing double-spend)
    client.claim(&latest_root, &nullifier, &employee, &20_000, &mock_proof);
}
