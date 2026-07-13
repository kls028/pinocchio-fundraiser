use pinocchio::{
    account_info::AccountInfo,
    entrypoint::ProgramResult,
    instruction::{AccountMeta, Instruction, Seed, Signer},
    program::{invoke, invoke_signed},
    program_error::ProgramError,
    pubkey::find_program_address,
};

use crate::{error::FundraiserError, state::Fundraiser};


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
    if fundraiser.data_len() < Fundraiser::LEN {
        return Err(ProgramError::InvalidAccountData);
    }

    let (fundraiser_pda, _) = find_program_address(
        &[b"fundraiser", maker.key().as_ref()],
        program_id,
    );

    if fundraiser.key() != &fundraiser_pda {
        return Err(ProgramError::InvalidArgument);
    }

    let (stored_maker, stored_mint, amount_to_raise, bump) = {
        let fundraiser_data = Fundraiser::from_bytes(unsafe {
            fundraiser.borrow_data_unchecked()
        });
        (
            fundraiser_data.maker(),
            fundraiser_data.mint_to_raise(),
            fundraiser_data.amount_to_raise(),
            fundraiser_data.bump(),
        )
    };
    if stored_maker != *maker.key() || stored_mint != *mint_to_raise.key() {
        return Err(ProgramError::InvalidArgument);
    }

    //init if needed for maker's ATA
    if maker_ata.data_len() == 0 {
        let create_ata_accounts = [
            AccountMeta::writable_signer(maker.key()),//payer (maker) is signer
            AccountMeta::writable(maker_ata.key()),
            AccountMeta::readonly(maker.key()), //authority for our new ATA
            AccountMeta::readonly(mint_to_raise.key()),
            AccountMeta::readonly(system_program.key()),
            AccountMeta::readonly(token_program.key()),
        ];
        
        let create_ata_ix = Instruction {
            program_id: associated_token_program.key(),
            accounts: &create_ata_accounts,
            data: &[],
        };
        //invoke, not invoke_signed because maker is signing the transaction
        invoke(
            &create_ata_ix,
            &[
                maker,
                maker_ata,
                maker,
                mint_to_raise,
                system_program,
                token_program,
            ],
        )?;
    }

    let vault_data = unsafe { vault.borrow_data_unchecked()};
    if vault_data.len() <72 {
        return Err(ProgramError::InvalidAccountData);
    }
    //amount is at byte 64 (mint key (32) + authority key (32) = idx nr 64)
    let vault_amount = u64::from_le_bytes(
        vault_data[64..72]
            .try_into()
            .map_err(|_| ProgramError::InvalidAccountData)?,
    );
    if vault_amount < amount_to_raise {
        return Err(FundraiserError::TargetNotMet.into());
    }

    let mut transfer_data = [0_u8; 9];
    transfer_data[0] = 3; //SPL token transfer
    transfer_data[1..].copy_from_slice(&vault_amount.to_le_bytes());

    let transfer_accounts = [
        AccountMeta::writable(vault.key()),//from vault PDA
        AccountMeta::writable(maker_ata.key()),//to maker's ATA
        AccountMeta::readonly_signer(fundraiser.key()), //fundraiser is the authority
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

    //invoke_signed because fundraiser pda is signer
    invoke_signed(
        &transfer_ix,
        &[vault, maker_ata, fundraiser],
        &fundraiser_signers,
    )?;

    //closing fundraiser state account
    let maker_lamports = unsafe { *maker.borrow_lamports_unchecked() };
    let fundraiser_lamports = unsafe { *fundraiser.borrow_lamports_unchecked() };
    let destination_lamports = maker_lamports
        .checked_add(fundraiser_lamports)
        .ok_or(ProgramError::InvalidArgument)?;

    unsafe {
        *maker.borrow_mut_lamports_unchecked() = destination_lamports;
        *fundraiser.borrow_mut_lamports_unchecked() = 0;
        fundraiser.borrow_mut_data_unchecked().fill(0);
    }

    Ok(())
}