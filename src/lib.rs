use pinocchio::{
    account_info::AccountInfo,
    entrypoint,
    entrypoint::ProgramResult,
    program_error::ProgramError,
    pubkey::Pubkey,
};

pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;

entrypoint!(process_instruction);

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, rest) = instruction_data
        .split_first()
        .ok_or(ProgramError::InvalidInstructionData)?;

    match discriminator {
        //initialize
        0 => {
            if rest.len() != 9 {
                return Err(ProgramError::InvalidInstructionData);
            }
            let amount = u64::from_le_bytes(
                rest[0..8]
                    .try_into()
                    .map_err(|_| ProgramError::InvalidInstructionData)?,
            );
            let duration = rest[8];
            instructions::initialize::process_initialize(
                program_id,
                accounts,
                amount,
                duration,
            )
        }
        //contribute
        1 => {
            if rest.len() != 8 {
                return Err(ProgramError::InvalidInstructionData);
            }
            let amount = u64::from_le_bytes(
                rest
                    .try_into()
                    .map_err(|_| ProgramError::InvalidInstructionData)?,
            );
            instructions::contribute::process_contribute(
                program_id,
                accounts,
                amount,
            )
        }
        //checker
        2 => instructions::checker::process_check_contributions(program_id, accounts),
        //refund
        3 => instructions::refund::process_refund(program_id, accounts),
        //undefined
        _ => Err(ProgramError::InvalidInstructionData),
    }
}
