use pinocchio::{
    account_info::AccountInfo,
    cpi::invoke_signed,
    error::ProgramError,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    sysvars::clock::Clock,
    ProgramResult,
};
use crate::{
    state::{Contributor, Fundraiser},
    constants::SECONDS_TO_DAYS,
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
        system_program
    ] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !contributor.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    let (fundraiser_pda, _) = Pubkey::find_program_address (
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );

    if fundraiser.key() != &fundraiser_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let fundraiser_data = Fundraiser::from_bytes_mut(
        unsafer { &mut *fundraiser.borrow_mut_data_unchecked()}
    );

    if fundraiser_data.mint_to_raise() != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }

    let (contributor_pda, _) = Pubkey::find_program_address(
        &[b"contributor",fundraiser_key().as_ref(), contributor.key().as_ref()],
        program_id,
    );

    if contributor_account.key() != &contributor_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let contributor_data = Contributor::from_bytes(
        unsafe { contributor_account.borrow_data_unchecked()}
    );
    let amount_to_refund = contributor_data.amount();

    let current_time = Clock::get()?.unix_timestamp;
    let elapsed_days = ((current_time - fundraiser_data.time_started())/ SECONDS_TO_DAYS) as u8;

    if elapsed_days <= fundraiser_data.duration() {
        return Err(FundraiserError::FundraiserNotEnded.into());
    }

    let vault_data = unsafe { vault.borrow_data_unchecked()};
    if vault_data.len() < 72 {
        return Err(ProgramError::InvalidAccountData);
    }
    //amount is at byte 64 (mint key (32) + authority key (32) = idx nr 64)
    let vault_amount = u64::from_le_bytes(vault_data[64..72].try_into().unwrap());

    if vault_amount >= fundraiser_data.amount_to_raise() {
        return Err(FundraiserError::TargetMet.into());
    }

    let mut transfer_data = Vec::with_capacity(9);
    transfer_data.push(3); //SPL transfer
    transfer_data.extend_from_slice(&amount_to_refund.to_le_bytes());

    let transfer_ix = Instruction {
        program_id: token_program.key(),
        accounts: vec![
            AccountMeta::new(vault.key(),false), 
            AccountMeta::new(contributor_ata.key(),false),
            AccountMeta::readonly(fundraiser.key(),true), //authority, fundraiser is a signer
        ],
        data: transfer_data,
    };

    let bump_slice = &[fundraiser_data.bump()];
    let signer_seeds: &[&[u8]] = &[
        b"fundraiser".as_ref(),
        maker.key().as_ref(),
        bump_slice,
    ];

    invoke_signed(
        &transfer_ix,
        &[
            vault.clone(),
            contributor_ata.clone(),
            fundraiser.clone(),
            token_program.clone(),
        ],
        &[signer_seeds],
    )?;

    // Update the fundraiser state by reducing the amount contributed
    fundraiser_data.set_current_amount(fundraiser_data.current_amount() - amount_to_refund);

    //closing contributor_account procedure
    unsafe{
        let destination_lamports = *contributor.borrow_lamports_unchecked();
        let source_lamports = *contributor_account.borrow_lamports_unchecked();

        *contributor.borrow_mut_lamports_unchecked() = destination_lamports + source_lamports;
        *contributor_account.borrow_mut_lamports_unchecked() = 0; //closing account
        contributor_account.borrow_mut_data_unchecked().fill(0); //zeroing account data
    }

    Ok(())

}