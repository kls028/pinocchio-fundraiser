use pinocchio::{
    account_info::AccountInfo, 
    entrypoint, 
    error::ProgramError, 
    pubkey::Pubkey, 
    ProgramResult
};

pub mod constants;
pub mod error;
pub mod state;

pub mod initialize;
pub mod contribute;
pub mod refund;
pub mod checker;

use error::FundraiserError;

entrypoint!(process_instruction);

pub fn process_instruction(
    program_id: &Pubkey,
    accounts: &[AccountInfo],
    instruction_data: &[u8],
) -> ProgramResult {
    if instruction_data.is_empty() {
        return Err(ProgramError::InvalidInstructionData);
    }

    let (discriminator, rest) = instruction_data.split_first().unwrap();

    match discriminator {
        //initialize
        0 => {
            if rest.len() <9{
                return Err(ProgramError::InvalidInstructionData);
            }

            let amount = u64::from_le_bytes(rest[0..8].try_into().unwrap());
            let duration = rest[8];

            initialize::process_initialize(program_id, accounts, amount, duration)
        }
        //contribute
        1 => {
            if rest.len() <8 {
                return Err(ProgramError::InvalidInstructionData);
            }

            let amount = u64::from_le_bytes(rest[0..8].try_into().unwrap());
            contribute::process_contribute(program_id,accounts,amount)
        }
        //checker
        2 => {
            checker::process_check_contributions(program_id,accounts)
        }
        //refund
        3 => {
            refund::process_refund(program_id,accounts)
        }
        //undefined
        _ => {
            Err(ProgramError::InvalidInstructionData)
        }
    }
}