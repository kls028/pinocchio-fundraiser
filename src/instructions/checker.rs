use pinocchio::{
    account_info::AccountInfo,
    cpi::{invoke, invoke_signed},
    error::ProgramError,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
    ProgramResult,
};
use crate::state::Fundraiser;

pub fn process_check_contributions(
    program_id: &pinocchio::pubkey::Pubkey,
    accounts: &[AccountInfo],
) -> ProgramResult {

    let [
        maker,
        mint_to_raise,
        fundraiser,
        vault,
        maker_ata,
        token_program,
        system_program,
        associated_token_program,
    ] = accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };

    if !maker.is_signer() { 
        return Err(ProgramError::MissingRequiredSignature);
    }

    let (fundraiser_pda, _) = Pubkey::find_program_address(
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );
    if fundraiser_key != &fundraiser_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let fundraiser_data = Fundraiser::from_bytes(
        unsafe { fundraiser.borrow_data_unchecked()}
    );

    if fundraiser_data.maker() != *maker.key() {
        return Err(ProgramError::InvalidArgument);
    }

    if fundraiser_data.mint_to_raise() != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }
    //init if needed for maker's ATA
    if maker_ata.data_len() == 0 {
        let create_ata_ix = Instruction {
            program_id: associated_token_program.key(),
            accounts: vec![
                AccountMeta::new(maker.key(), true), //payer is Signer
                AccountMeta::new(maker_ata.key(),false),
                AccountMeta::readonly(maker.key(),false), //authority for our new ATA
                AccountMeta::readonly(mint_to_raise.key(),false),
                AccountMeta::readonly(system_program.key(),false),
                AccountMeta::readonly(token_program.key(),false),
            ],
            data: vec![],
        };
        //invoke, not invoke_signed because maker is signing the transaction
        invoke(
            &create_ata_ix,
            &[
                maker.clone(),
                maker_ata.clone(),
                maker.clone(),
                mint_to_raise.clone(),
                system_program.clone(),
                token_program.clone(),
                associated_token_program.clone(),
            ]
        )?;
    }

    let vault_data = unsafe { vault.borrow_data_unchecked()};
    if vault_data.len() <72 {
        return Err(ProgramError::InvalidAccountData);
    }
    //amount is at byte 64 (mint key (32) + authority key (32) = idx nr 64)
    let vault_amount = u64::from_le_bytes(vault_data[64..72].try_into().unwrap());

    if vault_amount < fundraiser_data.amount_to_raise() {
        return Err(FundraiserError::TargetNotMet.into());
    }

    let mut transfer_data = Vec::with_capacity(9);
    transfer_data.push(3); //SPL transfer
    transfer_data.extend_from_slice(&vault_amount.to_le_bytes());

    let transfer_ix = Instruction {
        program_id: token_program.key(),
        accounts: vec![
            AccountMeta::new(vault.key(),false), //from vault PDA
            AccountMeta::new(maker_ata.key(),false), //to maker's ATA
            AccountMeta::readonly(fundraiser.key(),true) //fundraiser is the authority
        ],
        data: transfer_data,
    };

    let bump_slice = &[fundraiser_data.bump()];
    let signer_seeds: &[&[u8]] = &[
        b"fundraiser".as_ref(),
        maker.key().as_ref(),
        bump_slice,
    ];
    //invoke_signed because fundraiser pda is signer
    invoke_signed(
        &transfer_ix,
        &[
            vault.clone(),
            maker_ata.clone(),
            fundraiser.clone(),
            token_program.clone(),
        ],
        &[signer_seeds]
    )?;

    //closing maker_ata account
    unsafe {
        let destination_lamports = *maker.borrow_lamports_unchecked();
        let source_lamports = *fundraiser.borrow_lamports_unchecked();

        *maker.borrow_mut_lamports_unchecked() = destination_lamports + source_lamports;

        *fundraiser.borrow_mut_lamports_unchecked() = 0;

        fundraiser.borrow_mut_data_unchecked().fill(0);
    }

    Ok(())
}