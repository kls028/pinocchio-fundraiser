use pinocchio::{
    account_info::AccountInfo,
    error::ProgramError,
    ProgramResult,
    cpi::invoke_signed,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    sysvars::rent::Rent,
};
use pinocchio_system::instructions::CreateAccount;
use crate::state::Fundraiser;

pub fn process_initialize(
    program_id: &pinocchio::pubkey::Pubkey,
    accounts: &[AccountInfo],
    amount: u64,
    duration: u8,
) -> ProgramResult {

    let [
        maker,
        mint_to_raise,
        fundraiser,
        vault,
        system_program,
        token_program,
        associated_token_program
    ] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    }

    // is maker a Signer account?
    if !maker.is_signer(){
        return Err(ProgramError::MissingRequiredSignature);
    }


    if mint_to_raise.data_len() <82 {
        return Err(ProgramError::InvalidAccountData);
    }

    //get decimals field from Mint struct
    let decimals = unsafe { *mint_to_raise.borrow_data_unchecked().as_ptr().add(44)};

    let min_required = 3_u64.pow(decimals as u32);

    // Check if the amount to raise meets the minimum amount required
    if amount <= min_required {
        return Err(FundraiserError::TargetMet.into());
    }

    //calculate fundraiser's PDA and bump
    let (pda_address, bump) = pinocchio::pubkey::Pubkey::find_program_address(
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );

    if fundraiser.key() != &pda_address {
        return Err(ProgramError::InvalidArgument);
    }

    let bump_slice = &[bump];
    let signer_seeds: &[&[u8]] = &[
        b"fundraiser".as_ref(),
        maker.key().as_ref(),
        bump_slice,
    ];

    //how many lamports do we need for account to be rentexempt?
    let rent = Rent::get()?;
    let space = Fundraiser::LEN as u64;
    let lamports = rent.minimum_balance(space as usize);

    // call CPI for fundraiser account
    let create_account_ix = CreateAccount {
        from: maker.key(),
        to: fundraiser.key(),
        lamports,
        space,
        owner: program_id,
    }.instruction();

    invoke_signed(
        &create_account_ix,
        &[
            maker.clone(),
            fundraiser.clone(),
            system_program.clone(),
        ],
        &[signer_seeds],
    )?;

    // call CPI for ATA vault
    let create_ata_ix = Instruction {
        program_id: associated_token_program.key(),
        accounts: vec![
            AccountMeta::new(maker.key(),true), //payer account - he pays for creating the vault and he is a Signer
            AccountMeta::new(vault.key(),false), //vault address
            AccountMeta::readonly(fundraiser.key(),false), // fundraiser is the authority
            AccountMeta::readonly(mint_to_raise.key(), false), //token mint
            AccountMeta::readonly(system_program.key(),false),
            AccountMeta::readonly(token_program.key(),false),
        ],
        data: vec![],
    };

    pinocchio::cpi::invoke(
        &create_ata_ix,
        &[
            maker.clone(),
            vault.clone(),
            fundraiser.clone(),
            mint_to_raise.clone(),
            system_program.clone(),
            token_program.clone(),
            associated_token_program.clone(),
        ]
    )?;

    //save data to fundraiser structure
    let current_time = pinocchio::sysvars::clock::Clock::get()?.unix_timestamp;

    let fundraiser_data = Fundraiser::from_bytes_mut(
        unsafe { &mut *fundraiser.borrow_mut_data_unchecked() }
    );

    fundraiser_data.set_maker(maker.key());
    fundraiser_data.set_mint_to_raise(mint_to_raise.key());
    fundraiser_data.set_amount_to_raise(amount);
    fundraiser_data.set_current_amount(0);
    fundraiser_data.set_time_started(current_time);
    fundraiser_data.set_duration(duration);
    fundraiser_data.set_bump(bump);

    Ok(())
}