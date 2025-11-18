import * as anchor from "@coral-xyz/anchor";
import { expect } from "chai";
import * as fs from "fs";

describe("ZORD Anchor Program", () => {
  // --------------------------------------------
  // SETUP PROVIDER + PROGRAM
  // --------------------------------------------
  const provider = anchor.AnchorProvider.local();
  anchor.setProvider(provider);

  // TypeScript often cannot infer IDL fields → force-cast to any
  const program: any = anchor.workspace.Zord;

  it("runs Arcium WASM -> Anchor flow", async () => {
    // --------------------------------------------------------
    // 1. LOAD ARCIUM WASM MODULE  (FIXED WebAssembly error)
    // --------------------------------------------------------
    const wasmPath =
      "../arcium-module/target/wasm32-unknown-unknown/release/zord_arcium_module.wasm";

    const wasmBytes = fs.readFileSync(wasmPath);

    // FIX: TypeScript doesn’t know global WebAssembly → cast to any
// @ts-ignore
const wasmModule = await WebAssembly.instantiate(wasmBytes, {});

    const instance = wasmModule.instance;

    const {
      memory,
      alloc,
      dealloc,
      verify_kyc,
      get_last_output_len,
    } = instance.exports as any;

    // --------------------------------------------------------
    // 2. PREPARE SAMPLE INPUT
    // --------------------------------------------------------
    const input = {
      passport_hash: "dummy",
      pan_hash: "dummy",
      name_passport: "Devansh",
      dob_passport: "2004-06-11",
      passport_no: "Z1234567",
      name_pan: "Devansh",
      dob_pan: "2004-06-11",
      pan_no: "ABCDE1234F",
    };

    const inputBytes = Buffer.from(JSON.stringify(input));

    // --------------------------------------------------------
    // 3. EXECUTE THE WASM VERIFICATION
    // --------------------------------------------------------
    const ptr = alloc(inputBytes.length);
    new Uint8Array(memory.buffer, ptr, inputBytes.length).set(inputBytes);

    const outPtr = verify_kyc(ptr, inputBytes.length);
    const outLen = get_last_output_len();

    const outputJson = Buffer.from(
      new Uint8Array(memory.buffer, outPtr, outLen)
    ).toString("utf8");

    console.log("Arcium Output:", outputJson);

    dealloc(ptr, inputBytes.length);
    dealloc(outPtr, outLen);

    // --------------------------------------------------------
    // 4. PREPARE PDA
    // --------------------------------------------------------
    const user = provider.wallet.publicKey;

    const [kycPda] = anchor.web3.PublicKey.findProgramAddressSync(
      [Buffer.from("kyc"), user.toBuffer()],
      program.programId
    );

    // --------------------------------------------------------
    // 5. INITIALIZE THE PDA
    // --------------------------------------------------------
    await program.methods
      .initializeKyc()
      .accounts({
        user,
        kycAccount: kycPda,
        systemProgram: anchor.web3.SystemProgram.programId,
      })
      .rpc();

    // --------------------------------------------------------
    // 6. SUBMIT ATTESTATION FROM WASM OUTPUT
    // --------------------------------------------------------
    await program.methods
      .submitAttestation(outputJson)
      .accounts({
        user,
        kycAccount: kycPda,
      })
      .rpc();

    // --------------------------------------------------------
    // 7. FETCH PDA STATE (FIXED TS ERROR)
    // --------------------------------------------------------
    // FIX: TypeScript doesn't know this exists → cast program.account as any
    const kycState = await (program.account as any).kycAccount.fetch(kycPda);

    console.log("On-chain KYC state:", kycState);

    // --------------------------------------------------------
    // 8. ASSERT RESULTS
    // --------------------------------------------------------
    expect(kycState.user.toBase58()).to.equal(user.toBase58());
    expect(kycState.attestationHash).to.be.an("array");
    expect(typeof kycState.isVerified).to.equal("boolean");
  });
});
