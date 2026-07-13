use pinocchio::{
    account_info::AccountInfo,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction, Seed, Signer},
    program::invoke,
    program_error::ProgramError,
    pubkey::find_program_address,
    sysvars::{clock::Clock, rent::Rent, Sysvar},
};
use pinocchio_system::instructions::CreateAccount;

use crate::{
    constants::{MAX_CONTRIBUTION_PERCENTAGE, PERCENTAGE_SCALER, SECONDS_TO_DAYS},
    error::FundraiserError,
    state::{Contributor, Fundraiser},
};

pub fn process_contribute(
    program_id: &pinocchio::pubkey::Pubkey,
    accounts: &[AccountInfo],
    amount: u64,
) -> ProgramResult {

    let [
        contributor,
        mint_to_raise,
        fundraiser,
        contributor_account,
        contributor_ata,
        vault,
        token_program,
        _system_program
    ] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !contributor.is_signer(){
        return Err(ProgramError::MissingRequiredSignature);
    }

    if fundraiser.data_len() < Fundraiser::LEN || mint_to_raise.data_len() < 82 {
        return Err(ProgramError::InvalidAccountData);
    }

    let (stored_maker, stored_mint, amount_to_raise, current_amount, time_started, duration) = {
        let fundraiser_data = Fundraiser::from_bytes(unsafe {
            fundraiser.borrow_data_unchecked()
        });
        (
            fundraiser_data.maker(),
            fundraiser_data.mint_to_raise(),
            fundraiser_data.amount_to_raise(),
            fundraiser_data.current_amount(),
            fundraiser_data.time_started(),
            fundraiser_data.duration(),
        )
    };

    let (fundraiser_pda, _) = find_program_address(
        &[b"fundraiser", stored_maker.as_ref()],
        program_id,
    );

    if fundraiser.key() != &fundraiser_pda || stored_mint != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }

    let (contributor_pda, contributor_bump) = find_program_address(
        &[
            b"contributor", 
            fundraiser.key().as_ref(), 
            contributor.key().as_ref()
        ],
        program_id,
    );

    if contributor_account.key() != &contributor_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let mut current_contributed = 0_u64;
    if contributor_account.data_len() == 0 {
        let rent = Rent::get()?;
        let space = Contributor::LEN as u64;
        let lamports = rent.minimum_balance(space as usize);

        let bump_seed = [contributor_bump];
        let contributor_seed_values = [
            Seed::from(b"contributor"),
            Seed::from(fundraiser.key().as_ref()),
            Seed::from(contributor.key().as_ref()),
            Seed::from(&bump_seed),
        ];
        let contributor_signers = [Signer::from(&contributor_seed_values)];

        CreateAccount {
            from: contributor,
            to: contributor_account,
            lamports,
            space,
            owner: program_id,
        }
        .invoke_signed(&contributor_signers)?;
    } else {
        if contributor_account.data_len() < Contributor::LEN {
            return Err(ProgramError::InvalidAccountData);
        }
        current_contributed = Contributor::from_bytes(unsafe {
            contributor_account.borrow_data_unchecked()
        })
        .amount();
    }

    let decimals = unsafe { *mint_to_raise.borrow_data_unchecked().as_ptr().add(44)};

    let min_required = 10_u64
        .checked_pow(decimals as u32)
        .ok_or(ProgramError::InvalidArgument)?;

    if amount < min_required {
        return Err(FundraiserError::ContributionTooSmall.into());
    }

    let max_contribution = amount_to_raise
        .checked_mul(MAX_CONTRIBUTION_PERCENTAGE)
        .and_then(|value| value.checked_div(PERCENTAGE_SCALER))
        .ok_or(ProgramError::InvalidArgument)?;
    if amount > max_contribution {
        return Err(FundraiserError::ContributionTooBig.into());
    }

    let new_contributed = current_contributed
        .checked_add(amount)
        .ok_or(ProgramError::InvalidArgument)?;
    if new_contributed > max_contribution {
        return Err(FundraiserError::MaximumContributionsReached.into());
    }

    let current_time = Clock::get()?.unix_timestamp;
    if current_time < time_started {
        return Err(ProgramError::InvalidAccountData);
    }

    let elapsed_days = (current_time - time_started) / SECONDS_TO_DAYS;
    if elapsed_days > i64::from(duration) {
        return Err(FundraiserError::FundraiserEnded.into());
    }

    let mut transfer_data = [0_u8; 9];
    transfer_data[0] = 3; // SPL Token Transfer
    transfer_data[1..].copy_from_slice(&amount.to_le_bytes());


    let transfer_accounts = [
        AccountMeta::writable(contributor_ata.key()), //from
        AccountMeta::writable(vault.key()), //to
        AccountMeta::readonly_signer(contributor.key()), //authority
    ];

    let transfer_ix = Instruction {
        program_id: token_program.key(),
        accounts: &transfer_accounts,
        data: &transfer_data,
    };
    
    //invoke not invoke_signed cause Contributor is a signer of transaction
    invoke(
        &transfer_ix,
        &[contributor_ata, vault, contributor],
    )?;

    let new_current_amount = current_amount
        .checked_add(amount)
        .ok_or(ProgramError::InvalidArgument)?;
    let fundraiser_data = Fundraiser::from_bytes_mut(unsafe {
        &mut *fundraiser.borrow_mut_data_unchecked()
    });
    fundraiser_data.set_current_amount(new_current_amount);

    let contributor_data = Contributor::from_bytes_mut(unsafe {
        &mut *contributor_account.borrow_mut_data_unchecked()
    });
    contributor_data.set_amount(new_contributed);
    
    Ok(())

}
