/// <reference types="node" />
/// <reference types="mocha" />

import * as fs from "fs";
import { expect } from "chai";

describe("Arcium WASM KYC Module", () => {
  it("loads and runs verify_kyc", async () => {
    // Path to WASM file
    const wasmPath =
      "./target/wasm32-unknown-unknown/release/zord_arcium_module.wasm";

    // Load WASM bytes
    const wasmBytes = fs.readFileSync(wasmPath);

    // Instantiate WASM with NO WASI (your module does not use WASI)
    const wasmModule = await WebAssembly.instantiate(wasmBytes, {});
    const instance = wasmModule.instance;

    // Extract exported functions + memory
    const {
      memory,
      alloc,
      dealloc,
      verify_kyc,
      get_last_output_len,
    } = instance.exports as any;

    // Sample input JSON for testing
    const input = {
      passport_hash: "dummy",
      pan_hash: "dummy",
      name_passport: "Devansh Palsapure",
      dob_passport: "2004-06-11",
      passport_no: "Z1234567",
      name_pan: "Devansh Palsapure",
      dob_pan: "2004-06-11",
      pan_no: "ABCDE1234F",
    };

    const inputBytes = Buffer.from(JSON.stringify(input));

    // Allocate buffer in WASM memory
    const ptrInput = alloc(inputBytes.length);
    new Uint8Array(memory.buffer, ptrInput, inputBytes.length).set(inputBytes);

    // Call the WASM function
    const ptrOut = verify_kyc(ptrInput, inputBytes.length);

    const outLen = get_last_output_len();
    const outBytes = new Uint8Array(memory.buffer, ptrOut, outLen);
    const outStr = Buffer.from(outBytes).toString("utf8");

    console.log("\nWASM OUTPUT:", outStr);

    // Free memory
    dealloc(ptrInput, inputBytes.length);
    dealloc(ptrOut, outLen);

    // Test expectation
    expect(outStr).to.be.a("string");
  });
});
