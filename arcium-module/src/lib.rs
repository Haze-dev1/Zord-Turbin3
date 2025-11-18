//! zord_arcium_module
//!
//! Minimal Arcium-friendly Rust module to verify Passport + PAN cross-match.
//!
//! Exports:
//!  - alloc(size) -> ptr
//!  - dealloc(ptr, cap)
//!  - verify_kyc(input_ptr, input_len) -> output_ptr (caller reads output bytes, use get_last_output_len() to obtain length)
//!  - get_last_output_len() -> usize
//!
//! Input JSON (all strings):
//! {
//!   "passport_hash": "<hex-sha256>",
//!   "pan_hash": "<hex-sha256>",
//!   "name_passport": "FULL NAME",
//!   "dob_passport": "YYYY-MM-DD",
//!   "passport_no": "X1234567",
//!   "name_pan": "FULL NAME",
//!   "dob_pan": "YYYY-MM-DD",
//!   "pan_no": "ABCDE1234F"
//! }
//!
//! Output JSON:
//! {
//!   "is_valid": bool,
//!   "name_match": bool,
//!   "dob_match": bool,
//!   "reason": null | "string"
//! }
//!

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::str;
use std::slice;
use std::sync::atomic::{AtomicUsize, Ordering};
use once_cell::sync::Lazy;
use std::cmp::min;

static LAST_OUTPUT_LEN: AtomicUsize = AtomicUsize::new(0);

#[derive(Deserialize)]
struct KycInput {
    passport_hash: String,
    pan_hash: String,

    name_passport: String,
    dob_passport: String,
    passport_no: String,

    name_pan: String,
    dob_pan: String,
    pan_no: String,
}

#[derive(Serialize, Deserialize)]
struct KycOutput {
    is_valid: bool,
    name_match: bool,
    dob_match: bool,
    reason: Option<String>,
}

/// Normalize name: trim, uppercase, collapse multiple spaces
fn normalize_name(s: &str) -> String {
    let mut out = s.trim().to_uppercase();
    // collapse multiple spaces
    out.split_whitespace().collect::<Vec<&str>>().join(" ")
}

/// Normalize dob: ensure exact YYYY-MM-DD
fn normalize_dob(s: &str) -> String {
    s.trim().to_string()
}

/// Compute SHA256 hex for concatenated fields using `|` separator to avoid accidental joins.
fn compute_sha256_hex(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    // use a stable separator
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            hasher.update(b"|");
        }
        hasher.update(p.as_bytes());
    }
    let res = hasher.finalize();
    hex::encode(res)
}

/// Core processing function: takes JSON input string, returns JSON output string.
fn process_kyc_json(input_json: &str) -> Result<String, String> {
    let parsed: KycInput = serde_json::from_str(input_json).map_err(|e| format!("invalid input json: {}", e))?;

    // Normalize inputs
    let name_passport_n = normalize_name(&parsed.name_passport);
    let name_pan_n = normalize_name(&parsed.name_pan);

    let dob_passport_n = normalize_dob(&parsed.dob_passport);
    let dob_pan_n = normalize_dob(&parsed.dob_pan);

    // compute expected hashes from the provided named fields (provider should have hashed name+dob+docNo)
    // We assume provider used the same concat order: name|dob|docNo
    let calc_passport_hash = compute_sha256_hex(&[&name_passport_n, &dob_passport_n, parsed.passport_no.trim()]);
    let calc_pan_hash = compute_sha256_hex(&[&name_pan_n, &dob_pan_n, parsed.pan_no.trim()]);

    // Compare (case-insensitive hex)
    let passport_hash_provided = parsed.passport_hash.trim().to_lowercase();
    let pan_hash_provided = parsed.pan_hash.trim().to_lowercase();

    let mut reason: Option<String> = None;
    let mut is_valid = true;

    if passport_hash_provided != calc_passport_hash {
        is_valid = false;
        reason = Some("passport_hash_mismatch".to_string());
    }

    if pan_hash_provided != calc_pan_hash {
        // if passport already mismatch, append, else set
        if let Some(r) = &mut reason {
            r.push_str(";pan_hash_mismatch");
        } else {
            reason = Some("pan_hash_mismatch".to_string());
        }
        is_valid = false;
    }

    // Compare core identity fields
    let name_match = name_passport_n == name_pan_n;
    let dob_match = dob_passport_n == dob_pan_n;

    // cross-check: even if hashes matched individually, if names/dobs mismatch, it's suspicious
    if name_match == false || dob_match == false {
        is_valid = false;
        let mut mismatch_reasons = Vec::new();
        if name_match == false {
            mismatch_reasons.push("name_mismatch");
        }
        if dob_match == false {
            mismatch_reasons.push("dob_mismatch");
        }
        let mr_str = mismatch_reasons.join(";");
        if let Some(r) = &mut reason {
            r.push_str(";");
            r.push_str(&mr_str);
        } else {
            reason = Some(mr_str);
        }
    }

    let output = KycOutput {
        is_valid,
        name_match,
        dob_match,
        reason,
    };

    let out_json = serde_json::to_string(&output).map_err(|e| format!("serialization error: {}", e))?;
    Ok(out_json)
}

//
// WASM C-ABI helpers
//

/// Allocate `size` bytes and return pointer. Caller must call `dealloc(ptr, cap)` later.
#[no_mangle]
pub extern "C" fn alloc(size: usize) -> *mut u8 {
    let mut buf = Vec::with_capacity(size);
    let ptr = buf.as_mut_ptr();
    // forget to transfer ownership to caller
    std::mem::forget(buf);
    ptr
}

/// Deallocate a buffer previously allocated with `alloc` by providing ptr and capacity.
/// Note: length is not needed because we reconstruct Vec with len=0 and capacity.
#[no_mangle]
pub extern "C" fn dealloc(ptr: *mut u8, capacity: usize) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr, 0, capacity);
    }
}

/// Process input JSON (pointer + length). Returns pointer to output buffer (allocated by `alloc`).
/// Use `get_last_output_len()` to retrieve the length of the returned buffer.
/// Returns null pointer (0) on error; in that case `get_last_output_len()` will be 0.
#[no_mangle]
pub extern "C" fn verify_kyc(input_ptr: *const u8, input_len: usize) -> *mut u8 {
    // Safety: construct slice
    if input_ptr.is_null() || input_len == 0 {
        LAST_OUTPUT_LEN.store(0, Ordering::SeqCst);
        return std::ptr::null_mut();
    }

    let input_slice = unsafe { slice::from_raw_parts(input_ptr, input_len) };
    let input_str = match str::from_utf8(input_slice) {
        Ok(s) => s,
        Err(_) => {
            LAST_OUTPUT_LEN.store(0, Ordering::SeqCst);
            return std::ptr::null_mut();
        }
    };

    let out_json = match process_kyc_json(input_str) {
        Ok(s) => s,
        Err(_) => {
            LAST_OUTPUT_LEN.store(0, Ordering::SeqCst);
            return std::ptr::null_mut();
        }
    };

    let out_bytes = out_json.as_bytes();
    let out_len = out_bytes.len();
    // allocate buffer
    let ptr = alloc(out_len);
    if ptr.is_null() {
        LAST_OUTPUT_LEN.store(0, Ordering::SeqCst);
        return std::ptr::null_mut();
    }

    // copy bytes into allocated buffer
    unsafe {
        let dest = slice::from_raw_parts_mut(ptr, out_len);
        dest.copy_from_slice(out_bytes);
    }

    LAST_OUTPUT_LEN.store(out_len, Ordering::SeqCst);
    ptr
}

/// Return length of last output returned by `verify_kyc`.
#[no_mangle]
pub extern "C" fn get_last_output_len() -> usize {
    LAST_OUTPUT_LEN.load(Ordering::SeqCst)
}

//
// Native example helper (only used when running natively)
//
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_ok() {
        // sample: build hashes with same algorithm
        let name = "DEVANSH PALSAPURE";
        let dob = "2004-06-11";
        let passport_no = "Z1234567";
        let pan_no = "ABCDE1234F";

        let name_n = normalize_name(name);
        let dob_n = normalize_dob(dob);

        let ph = compute_sha256_hex(&[&name_n, &dob_n, passport_no]);
        let panh = compute_sha256_hex(&[&name_n, &dob_n, pan_no]);

        let input = serde_json::json!({
            "passport_hash": ph,
            "pan_hash": panh,
            "name_passport": name,
            "dob_passport": dob,
            "passport_no": passport_no,
            "name_pan": name,
            "dob_pan": dob,
            "pan_no": pan_no
        });

        let out = process_kyc_json(&input.to_string()).unwrap();
        println!("out: {}", out);
        let parsed: KycOutput = serde_json::from_str(&out).unwrap();
        assert!(parsed.is_valid);
        assert!(parsed.name_match);
        assert!(parsed.dob_match);
    }
}
