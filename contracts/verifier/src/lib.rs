#![no_std]

use soroban_sdk::{
    contract, contractimpl, contracterror, contracttype, contractevent,
    Bytes, BytesN, Env, Vec,
};
use soroban_sdk::crypto::bn254::{Bn254G1Affine, Bn254G2Affine};

pub const G2_ONE_BYTES: [u8; 128] = [
    0x19, 0x8e, 0x93, 0x93, 0x92, 0x0d, 0x48, 0x3a, 0x72, 0x60, 0xbf, 0xb7, 0x31, 0xfb, 0x5d, 0x25,
    0xf1, 0xaa, 0x49, 0x33, 0x35, 0xa9, 0xe7, 0x12, 0x97, 0xe4, 0x85, 0xb7, 0xae, 0xf3, 0x12, 0xc2,
    0x18, 0x00, 0xde, 0xef, 0x12, 0x1f, 0x1e, 0x76, 0x42, 0x6a, 0x00, 0x66, 0x5e, 0x5c, 0x44, 0x79,
    0x67, 0x43, 0x22, 0xd4, 0xf7, 0x5e, 0xda, 0xdd, 0x46, 0xde, 0xbd, 0x5c, 0xd9, 0x92, 0xf6, 0xed,
    0x09, 0x06, 0x89, 0xd0, 0x58, 0x5f, 0xf0, 0x75, 0xec, 0x9e, 0x99, 0xad, 0x69, 0x0c, 0x33, 0x95,
    0xbc, 0x4b, 0x31, 0x33, 0x70, 0xb3, 0x8e, 0xf3, 0x55, 0xac, 0xda, 0xdc, 0xd1, 0x22, 0x97, 0x5b,
    0x12, 0xc8, 0x5e, 0xa5, 0xdb, 0x8c, 0x6d, 0xeb, 0x4a, 0xab, 0x71, 0x80, 0x8d, 0xcb, 0x40, 0x8f,
    0xe3, 0xd1, 0xe7, 0x69, 0x0c, 0x43, 0xd3, 0x7b, 0x4c, 0xe6, 0xcc, 0x01, 0x66, 0xfa, 0x7d, 0xaa
];

pub const G2_X_BYTES: [u8; 128] = [
    0x26, 0x0e, 0x01, 0xb2, 0x51, 0xf6, 0xf1, 0xc7, 0xe7, 0xff, 0x4e, 0x58, 0x07, 0x91, 0xde, 0xe8,
    0xea, 0x51, 0xd8, 0x7a, 0x35, 0x8e, 0x03, 0x8b, 0x4e, 0xfe, 0x30, 0xfa, 0xc0, 0x93, 0x83, 0xc1,
    0x01, 0x18, 0xc4, 0xd5, 0xb8, 0x37, 0xbc, 0xc2, 0xbc, 0x89, 0xb5, 0xb3, 0x98, 0xb5, 0x97, 0x4e,
    0x9f, 0x59, 0x44, 0x07, 0x3b, 0x32, 0x07, 0x8b, 0x7e, 0x23, 0x1f, 0xec, 0x93, 0x88, 0x83, 0xb0,
    0x04, 0xfc, 0x63, 0x69, 0xf7, 0x11, 0x0f, 0xe3, 0xd2, 0x51, 0x56, 0xc1, 0xbb, 0x9a, 0x72, 0x85,
    0x9c, 0xf2, 0xa0, 0x46, 0x41, 0xf9, 0x9b, 0xa4, 0xee, 0x41, 0x3c, 0x80, 0xda, 0x6a, 0x5f, 0xe4,
    0x22, 0xfe, 0xbd, 0xa3, 0xc0, 0xc0, 0x63, 0x2a, 0x56, 0x47, 0x5b, 0x42, 0x14, 0xe5, 0x61, 0x5e,
    0x11, 0xe6, 0xdd, 0x3f, 0x96, 0xe6, 0xce, 0xa2, 0x85, 0x4a, 0x87, 0xd4, 0xda, 0xcc, 0x5e, 0x55
];

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum VerifierError {
    InvalidProofLength = 1,
    InvalidPublicInputCount = 2,
    VerificationFailed = 3,
    VkNotSet = 4,
    NullifierAlreadyUsed = 5,
    SliceError = 6,
    G2PointNotOnCurve = 7,
    G1PointNotOnCurve = 8,
}

#[contracttype]
pub enum DataKey {
    Vk,
    Nullifier(BytesN<32>),
    VerifyCount,
}

#[contractevent]
pub struct VerifiedEvent {
    #[topic]
    pub nullifier: BytesN<32>,
    pub num_inputs: u32,
}

#[contract]
#[allow(non_camel_case_types)]
pub struct ultrahonk_verifier;

#[contractimpl]
impl ultrahonk_verifier {
    /// Initialize with the UltraHonk verification key.
    pub fn __constructor(env: Env, vk_bytes: Bytes) {
        env.storage().instance().set(&DataKey::Vk, &vk_bytes);
        env.storage().instance().set(&DataKey::VerifyCount, &0u64);
    }

    /// Verify an UltraHonk proof using KZG pairing check on BN254.
    ///
    /// BB UltraHonk proof format:
    ///   [4B BE input_count | N x 32B public inputs | commitments... | W(64) | W'(64)]
    ///
    /// VK format:
    ///   [circuit_size(4) | num_public_inputs(4) | pub_inputs_offset(4) |
    ///    commitments(K x 64)]
    ///
    /// - `proof_blob`: raw BB proof bytes
    /// - `public_inputs`: N x 32 bytes (field elements, big-endian)
    /// - `nullifier`: 32-byte anti-replay token
    pub fn verify(
        env: Env,
        proof_blob: Bytes,
        public_inputs: Bytes,
        nullifier: BytesN<32>,
    ) -> Result<bool, VerifierError> {
        // Nullifier check
        let nk = DataKey::Nullifier(nullifier.clone());
        if env.storage().persistent().has(&nk) {
            return Err(VerifierError::NullifierAlreadyUsed);
        }

        // Load VK
        let vk_bytes: Bytes = env
            .storage()
            .instance()
            .get(&DataKey::Vk)
            .ok_or(VerifierError::VkNotSet)?;

        // Instantiate verifier
        let verifier = ultrahonk_soroban_verifier::verifier::UltraHonkVerifier::new(&env, &vk_bytes)
            .map_err(|_| VerifierError::VkNotSet)?;

        // Verify the proof
        verifier.verify(&env, &proof_blob, &public_inputs)
            .map_err(|_| VerifierError::VerificationFailed)?;

        // Store nullifier on success
        env.storage().persistent().set(&nk, &true);

        // Increment verification counter
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::VerifyCount)
            .unwrap_or(0);
        env.storage().instance().set(&DataKey::VerifyCount, &(count + 1));

        // Emit event
        VerifiedEvent {
            nullifier,
            num_inputs: public_inputs.len() / 32,
        }
        .publish(&env);

        Ok(true)
    }

    /// Check if a nullifier has been used.
    pub fn is_nullifier_used(env: Env, nullifier: BytesN<32>) -> bool {
        env.storage()
            .persistent()
            .has(&DataKey::Nullifier(nullifier))
    }

    /// Get the total number of successful verifications.
    pub fn verify_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::VerifyCount)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod verifier_test {
    extern crate std;
    use super::*;
    use std::fs;

    #[test]
    fn test_fresh_proof_from_env() {
        // Verifies a proof file passed via env vars against the deployed VK.
        let proof_path = match std::env::var("TEST_PROOF") {
            Ok(p) => p,
            Err(_) => return, // skip when not driven externally
        };
        let pub_path = std::env::var("TEST_PUBLIC_INPUTS").expect("TEST_PUBLIC_INPUTS");

        let env = Env::default();
        let vk_data = fs::read("../../target/vk/vk").expect("Failed to read VK");
        let vk_bytes = Bytes::from_slice(&env, &vk_data);
        let address = env.register(ultrahonk_verifier, (vk_bytes,));
        let client = ultrahonk_verifierClient::new(&env, &address);

        let proof_data = fs::read(&proof_path).expect("read proof");
        let pub_data = fs::read(&pub_path).expect("read public inputs");
        let proof_blob = Bytes::from_slice(&env, &proof_data);
        let public_inputs = Bytes::from_slice(&env, &pub_data);
        let nullifier_bytes: [u8; 32] = pub_data[32..64].try_into().unwrap();
        let nullifier = BytesN::from_array(&env, &nullifier_bytes);

        let result = client.try_verify(&proof_blob, &public_inputs, &nullifier);
        std::println!("fresh proof verify result = {:?}", result);
        assert!(matches!(result, Ok(Ok(true))), "fresh proof must verify");
    }

    #[test]
    fn test_point_parsing() {
        let env = Env::default();

        // Load real VK
        let vk_data = fs::read("../../target/vk/vk").expect("Failed to read VK");
        let vk_bytes = Bytes::from_slice(&env, &vk_data);

        let address = env.register(ultrahonk_verifier, (vk_bytes,));
        let client = ultrahonk_verifierClient::new(&env, &address);

        // Load real proof
        let proof_data = fs::read("../../proofs/proof.bin/proof").expect("Failed to read proof");

        // Load real public inputs
        let pub_data = fs::read("../../proofs/proof.bin/public_inputs").expect("Failed to read public inputs");
        let public_inputs = Bytes::from_slice(&env, &pub_data);

        let proof_blob = Bytes::from_slice(&env, &proof_data);

        // Extract nullifier from public inputs (second input, bytes 32..64)
        let nullifier_bytes: [u8; 32] = pub_data[32..64].try_into().unwrap();
        let nullifier = BytesN::from_array(&env, &nullifier_bytes);

        std::println!("DEBUG TEST: vk_data.len() = {}, proof_blob.len() = {}, public_inputs.len() = {}", vk_data.len(), proof_blob.len(), public_inputs.len());

        let result = client.verify(&proof_blob, &public_inputs, &nullifier);
        std::println!("DEBUG TEST: result = {:?}", result);
        assert!(result, "Verify must succeed!");
    }
}
