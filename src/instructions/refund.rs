use pinocchio::{
    account_info::AccountInfo,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction, Seed, Signer},
    program::invoke_signed,
    program_error::ProgramError,
    pubkey::find_program_address,
    sysvars::{clock::Clock, Sysvar},
};

use crate::{
    constants::SECONDS_TO_DAYS,
    error::FundraiserError,
    state::{Contributor, Fundraiser},
};

pub fn process_refund(
    program_id: &pinocchio::pubkey::Pubkey,
    accounts: &[AccountInfo],
) -> ProgramResult {

    let [
        contributor,
        maker,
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

    if !contributor.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    if fundraiser.data_len() < Fundraiser::LEN
        || contributor_account.data_len() < Contributor::LEN
    {
        return Err(ProgramError::InvalidAccountData);
    }

    let (fundraiser_pda, _) = find_program_address(
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );

    if fundraiser.key() != &fundraiser_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let (stored_maker, stored_mint, amount_to_raise, current_amount, time_started, duration, bump) = {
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
            fundraiser_data.bump(),
        )
    };
    if stored_maker != *maker.key() || stored_mint != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }

    let (contributor_pda, _) = find_program_address(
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

    let amount_to_refund = Contributor::from_bytes(unsafe {
        contributor_account.borrow_data_unchecked()
    })
    .amount();
    if amount_to_refund == 0 {
        return Err(FundraiserError::InvalidAmount.into());
    }

    let current_time = Clock::get()?.unix_timestamp;
    if current_time < time_started {
        return Err(ProgramError::InvalidAccountData);
    }
    let elapsed_days = (current_time - time_started) / SECONDS_TO_DAYS;
    if elapsed_days <= i64::from(duration) {
        return Err(FundraiserError::FundraiserNotEnded.into());
    }

    let vault_data = unsafe { vault.borrow_data_unchecked()};
    if vault_data.len() < 72 {
        return Err(ProgramError::InvalidAccountData);
    }
    //amount is at byte 64 (mint key (32) + authority key (32) = idx nr 64)
    let vault_amount = u64::from_le_bytes(
        vault_data[64..72]
            .try_into()
            .map_err(|_| ProgramError::InvalidAccountData)?,
    );
    if vault_amount >= amount_to_raise {
        return Err(FundraiserError::TargetMet.into());
    }
    if vault_amount < amount_to_refund {
        return Err(ProgramError::InsufficientFunds);
    }

    let mut transfer_data = [0_u8; 9];
    transfer_data[0] = 3; //SPL token transfer
    transfer_data[1..].copy_from_slice(&amount_to_refund.to_le_bytes());

    let transfer_accounts = [
        AccountMeta::writable(vault.key()),
        AccountMeta::writable(contributor_ata.key()),
        AccountMeta::readonly_signer(fundraiser.key()), //authority, fundraiser is signer
    ];

    let transfer_ix = Instruction {
        program_id: token_program.key(),
        accounts: &transfer_accounts,
        data: &transfer_data,
    };

    let bump_seed = [bump];
    let fundraiser_seed_values = [
        Seed::from(b"fundraiser"),
        Seed::from(maker.key().as_ref()),
        Seed::from(&bump_seed),
    ];  
    let fundraiser_signers = [Signer::from(&fundraiser_seed_values)];

    invoke_signed(
        &transfer_ix,
        &[
            vault,
            contributor_ata,
            fundraiser,
            token_program,
        ],
        &fundraiser_signers,
    )?;

    // Update the fundraiser state by reducing the amount contributed
    let new_current_amount = current_amount
        .checked_sub(amount_to_refund)
        .ok_or(ProgramError::InvalidAccountData)?;
    let fundraiser_data = Fundraiser::from_bytes_mut(unsafe {
        &mut *fundraiser.borrow_mut_data_unchecked()
    });
    fundraiser_data.set_current_amount(new_current_amount);

    let contributor_lamports = unsafe { *contributor.borrow_lamports_unchecked() };
    let account_lamports = unsafe { *contributor_account.borrow_lamports_unchecked() };
    let destination_lamports = contributor_lamports
        .checked_add(account_lamports)
        .ok_or(ProgramError::InvalidArgument)?;

    //closing contributor_account procedure
    unsafe{
        *contributor.borrow_mut_lamports_unchecked() = destination_lamports;
        *contributor_account.borrow_mut_lamports_unchecked() = 0; //closing account
        contributor_account.borrow_mut_data_unchecked().fill(0); //zeroing account data
    }

    Ok(())
}