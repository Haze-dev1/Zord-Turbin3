use anchor_lang::prelude::*;

pub mod instructions;
pub mod state;
pub mod errors;

use instructions::*;

declare_id!("CxoXZWX49mcTn5bXqEuUMjFubGt1m1fHMGVYyB2uwY3L");

#[program]
pub mod zord {
    use super::*;

    pub fn initialize_kyc(ctx: Context<InitializeKyc>) -> Result<()> {
        instructions::initialize_kyc::handle(ctx)
    }

    pub fn submit_attestation(
        ctx: Context<SubmitAttestation>,
        attestation_json: String,
    ) -> Result<()> {
        instructions::submit_attestation::handle(ctx, attestation_json)
    }
}

