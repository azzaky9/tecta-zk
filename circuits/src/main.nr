use dep::poseidon::poseidon::bn254;

fn main(
    // Public Inputs (Visible to the on-chain verifier)
    root: pub Field,
    nullifier: pub Field,
    recipient: pub Field, // Destination wallet address represented as a Field
    amount: pub Field,

    // Private Inputs (Only known by the employee locally)
    secret_key: Field,
    salt: Field,
    index: Field,
    hash_path: [Field; 8], // Merkle sibling path
) {
    // 1. Derive the employee's public identifier from their secret key
    let public_key = bn254::hash_1([secret_key]);

    // 2. Recompute the leaf commitment
    let commitment = bn254::hash_3([amount, public_key, salt]);

    // 3. Verify that the commitment belongs to the Merkle tree root (computed natively)
    let indices: [u1; 8] = index.to_le_bits();
    let mut node = commitment;

    for i in 0..8 {
        let (hash_left, hash_right) = if indices[i] != 0 {
            (hash_path[i], node)
        } else {
            (node, hash_path[i])
        };
        node = bn254::hash_2([hash_left, hash_right]);
    }
    assert(node == root);

    // 4. Compute the unique nullifier to prevent double-spending
    let computed_nullifier = bn254::hash_2([secret_key, salt]);
    assert(computed_nullifier == nullifier);

    // 5. Enforce that the recipient address cannot be zero (proof hijacking prevention)
    assert(recipient != 0);
}
