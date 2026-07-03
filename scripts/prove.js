import { Noir } from '@noir-lang/noir_js';
import { BarretenbergBackend } from '@noir-lang/backend_barretenberg';
import { poseidon } from 'cil-poseidon'; // Library for Poseidon hashing in JS
import circuitJson from '../circuits/target/payroll_circuit.json' assert { type: 'json' };

/**
 * 1. HR Side: Generates commitments for a list of employees to perform a batch disburse
 */
export function generateCommitments(payrollList) {
  // payrollList structure: [{ amount: 1500, publicKey: "...", salt: "..." }]
  return payrollList.map(item => {
    // commitment = Poseidon(amount, publicKey, salt)
    const commitment = poseidon([item.amount, item.publicKey, item.salt]);
    return commitment;
  });
}

/**
 * 2. Employee Side: Generates a proof to claim payroll privately
 */
export async function generateClaimProof(employeeSecrets, publicInputs) {
  // Initialize Noir and the Barretenberg backend
  const backend = new BarretenbergBackend(circuitJson);
  const noir = new Noir(circuitJson);

  // Compute the nullifier locally to submit alongside the proof
  const nullifier = poseidon([employeeSecrets.privateKey, employeeSecrets.salt]);

  const inputs = {
    root: publicInputs.root,                   // Public Merkle Root
    nullifier: nullifier,                     // Nullifier (Poseidon(secret_key, salt))
    recipient: publicInputs.recipientAddress, // Fresh wallet address (represented as Field)
    amount: employeeSecrets.amount,           // Individual salary amount

    // Hidden private inputs
    secret_key: employeeSecrets.privateKey,
    salt: employeeSecrets.salt,
    index: employeeSecrets.treeIndex,
    hash_path: employeeSecrets.siblingPath    // Sibling hashes path
  };

  console.log("Generating Zero-Knowledge claim proof...");
  const { proof, publicInputs: derivedPublicInputs } = await noir.generateProof(inputs);
  
  return {
    proof: Buffer.from(proof).toString('hex'), // Send as hex string to Soroban
    nullifier: nullifier,
    publicInputs: derivedPublicInputs
  };
}
