use pinocchio::{
    account_info::AccountInfo,
    cpi::{invoke, invoke_signed},
    error::ProgramError,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    sysvars::{clock::Clock, rent::Rent},
    ProgramResult,
};
use pinocchio_system::instructions::CreateAccount;
use crate::{
    state::{Fundraiser, Contributor},
    constants::{MAX_CONTRIBUTION_PERCENTAGE, PERCENTAGE_SCALER, SECONDS_TO_DAYS},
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
        system_program
    ] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !contributor.is_signer(){
        return Err(ProgramError::MissingRequiredSignature);
    }

    let (fundraiser_pda, _ ) = Pubkey::find_program_address(
        &[b"fundraiser", fundraiser.borrow_data_unchecked()[0..32].as_ref()],
        program_id,
    );
    if fundraiser.key() != &fundraiser_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let fundraiser_data = Fundraiser::from_bytes_mut(
        unsafe { &mut *fundraiser.borrow_mut_data_unchecked()}
    );

    if fundraiser_data.mint_to_raise() != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }

    let (contributor_pda, bump) = Pubkey::find_program_address(
        &[b"contributor", fundraiser.key().as_ref(), contributor.key().as_ref()],
        program_id,
    );

    if contributor_account.key() != &contributor_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let mut current_contributed = 0;
    if contributor_account.data_len() == 0 {
        let rent = Rent::get()?;
        let space = Contributor::LEN as u64;
        let lamports = rent.minimum_balance(space as usize);

        let bump_slice = &[bump];
        let signer_seeds: &[&[u8]] = &[
            b"contributor".as_ref(),
            fundraiser_key.as_ref(),
            contributor_key.as_ref(),
            bump_slice,
        ];

        let create_account_ix = CreateAccount {
            from: contributor.key(),
            to: contributor_account.key(),
            lamports,
            space,
            owner: program_id,
        }.instruction();

        invoke_signed(
            &create_account_ix,
            &[contributor.clone(), contributor_account.clone(),system_program.clone()],
            &[signer_seeds],
        )?;
    } else {
        len existing_data = Contributor::from_bytes(
            unsafe { contributor_account.borrow_data_unchecked() }
        );
        current_contributed = existing_data.amount();
    }

    let decimals = unsafe { *mint_to_raise.borrow_data_unchecked().as_ptr().add(44)};
    let min_required = 10_u64.pow(decimals as u32);

    if amount <= min_required {
        return Err(FundraiserError::ContributionTooSmall.into());
    }

    let max_contribution = (fundraiser_data.amount_to_raise() * MAX_CONTRIBUTION_PERCENTAGE) / PERCENTAGE_SCALER;
    if amount > max_contribution {
        return Err(FundraiserError::ContributionTooBig.into());
    }

    if current_contributed + amount > max_contribution {
        return Err(FundraiserError::MaximumContributionsReached.into());
    }

    let current_time = Clock::get()?.unix_timestamp;
    let elapsed_days = ((current_time - fundraiser_data.time_started()) / SECONDS_TO_DAYS) as u8;

    if elapsed_days > fundraiser_data.duration() {
        return Err(FundraiserError::FundraiserEnded.into());
    }

    let mut transfer_data = Vec::with_capacity(9);
    transfer_data.push(3); //SPL transfer
    transfer_data.extend_from_slice(&amount.to_le_bytes());

    let transfer_ix = Instruction {
        program_id: token_program.key(),
        accounts: vec![
            AccountMeta::new(contributor_ata.key(),false), //from
            AccountMeta::new(vault.key(),false), //to
            AccountMeta::readonly(contributor.key(),true), //authority
        ],
        data: transfer_data,
    };
    //invoke not invoke_signed cause Contributor is a signer of transaction
    invoke(
        &transfer_ix,
        &[
            contributor_ata.clone(),
            vault.clone(),
            contributor.clone(),
            token_program.clone(),
        ]
    )?;

    fundraiser_data.set_current_amount(fundraiser_data.current_amount() + amount);

    let contributor_data_mut = Contributor::from_bytes_mut(
        unsafe { &mut *contributor_account.borrow_mut_data_unchecked()}
    );

    contributor_data_mut.set_amount(current_contributed + amount);

    Ok(())

}
