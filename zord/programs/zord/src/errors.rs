use anchor_lang::prelude::*;

#[error_code]
pub enum ZordError {
    #[msg("Invalid attestation JSON")]
    InvalidJson,
}
