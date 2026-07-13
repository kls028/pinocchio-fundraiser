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
    constants::MIN_AMOUNT_TO_RAISE,
    error::FundraiserError,
    state::Fundraiser,
};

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
    };

    // is maker a Signer account?
    if !maker.is_signer(){
        return Err(ProgramError::MissingRequiredSignature);
    }

    // Legacy SPL Token Mint has 82 bytes; decimals is stored at offset 44.
    if mint_to_raise.data_len() <82 {
        return Err(ProgramError::InvalidAccountData);
    }

    //get decimals field from Mint struct
    let decimals = unsafe { *mint_to_raise.borrow_data_unchecked().as_ptr().add(44)};

    let token_unit = 10_u64
        .checked_pow(decimals as u32)
        .ok_or(ProgramError::InvalidArgument)?;
    let min_required = MIN_AMOUNT_TO_RAISE
        .checked_mul(token_unit)
        .ok_or(ProgramError::InvalidArgument)?;

    // Check if the amount to raise meets the minimum amount required
    if amount < min_required {
        return Err(FundraiserError::InvalidAmount.into());
    }

    //calculate fundraiser's PDA and bump
    let (pda_address, bump) = find_program_address(
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );

    if fundraiser.key() != &pda_address {
        return Err(ProgramError::InvalidArgument);
    }

    //how many lamports do we need for account to be rentexempt?
    let rent = Rent::get()?;
    let space = Fundraiser::LEN as u64;
    let lamports = rent.minimum_balance(space as usize);

    let bump_seed = [bump];
    let fundraiser_seed_values = [
        Seed::from(b"fundraiser"),
        Seed::from(maker.key().as_ref()),
        Seed::from(&bump_seed),
    ];
    let fundraiser_signers = [Signer::from(&fundraiser_seed_values)];

    // call CPI for fundraiser account
    CreateAccount {
        from: maker,
        to: fundraiser,
        lamports,
        space,
        owner: program_id,
    }.invoke_signed(&fundraiser_signers)?;

    // call CPI for ATA vault
    let create_ata_accounts = [
        AccountMeta::writable_signer(maker.key()), //payer account - he pays for creating the vault and he is a Signer
        AccountMeta::writable(vault.key()),//vault address
        AccountMeta::readonly(fundraiser.key()),// fundraiser is the authority
        AccountMeta::readonly(mint_to_raise.key()),//token mint
        AccountMeta::readonly(system_program.key()),
        AccountMeta::readonly(token_program.key()),
    ];
    let create_ata_ix = Instruction {
        program_id: associated_token_program.key(),
        accounts: &create_ata_accounts,
        data: &[],
    };

    invoke(
        &create_ata_ix,
        &[
            maker,
            vault,
            fundraiser,
            mint_to_raise,
            system_program,
            token_program,
        ],
    )?;

    //save data to fundraiser structure
    let current_time = Clock::get()?.unix_timestamp;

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