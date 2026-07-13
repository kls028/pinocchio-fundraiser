use solana_program_test::{processor, ProgramTest};
use solana_sdk::{
    account::Account,
    instruction::{AccountMeta, Instruction},
    program_option::COption,
    program_pack::Pack,
    pubkey::Pubkey,
    rent::Rent,
    signature::{Keypair, Signer},
    system_program,
    transaction::Transaction,
};
use spl_token::state::{Account as TokenAccount, Mint};
use std::str::FromStr;

#[tokio::test]
async fn test_initialize_fundraiser() {
    let program_id =
        Pubkey::from_str("Eoiuq1dXvHxh6dLx3wh9gj8kSAUpga11krTrbfF5XYsC").unwrap();
    let maker = Keypair::new();
    let mint = Keypair::new();

    let mut program_test = ProgramTest::new("pinocchio_fundraiser", program_id, None);

    program_test.prefer_bpf(false);

    program_test.add_program(
        "spl_token",
        spl_token::id(),
        processor!(spl_token::processor::Processor::process),
    );
    program_test.add_program(
        "spl_associated_token_account",
        spl_associated_token_account::id(),
        processor!(spl_associated_token_account::processor::process_instruction),
    );

    let decimals = 6_u8;
    let mint_state = Mint {
        mint_authority: COption::Some(Pubkey::new_unique()),
        supply: 0,
        decimals,
        is_initialized: true,
        freeze_authority: COption::None,
    };
    let mut mint_data = vec![0_u8; Mint::LEN];
    Mint::pack(mint_state, &mut mint_data).unwrap();
    program_test.add_account(
        mint.pubkey(),
        Account {
            lamports: Rent::default().minimum_balance(Mint::LEN),
            data: mint_data,
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );

    // Maker pays for both the fundraiser PDA and its associated token account.
    program_test.add_account(
        maker.pubkey(),
        Account {
            lamports: 5_000_000_000,
            data: vec![],
            owner: system_program::id(),
            executable: false,
            rent_epoch: 0,
        },
    );

    let (fundraiser_pda, expected_bump) = Pubkey::find_program_address(
        &[b"fundraiser", maker.pubkey().as_ref()],
        &program_id,
    );
    let vault = spl_associated_token_account::get_associated_token_address_with_program_id(
        &fundraiser_pda,
        &mint.pubkey(),
        &spl_token::id(),
    );

    let amount = 10_u64 * 10_u64.pow(decimals as u32);
    let duration = 7_u8;
    let mut instruction_data = Vec::with_capacity(10);
    instruction_data.push(0);
    instruction_data.extend_from_slice(&amount.to_le_bytes());
    instruction_data.push(duration);

    let initialize_ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new(maker.pubkey(), true),
            AccountMeta::new_readonly(mint.pubkey(), false),
            AccountMeta::new(fundraiser_pda, false),
            AccountMeta::new(vault, false),
            AccountMeta::new_readonly(system_program::id(), false),
            AccountMeta::new_readonly(spl_token::id(), false),
            AccountMeta::new_readonly(spl_associated_token_account::id(), false),
        ],
        data: instruction_data,
    };

    let (mut banks_client, payer, recent_blockhash) = program_test.start().await;
    let transaction = Transaction::new_signed_with_payer(
        &[initialize_ix],
        Some(&payer.pubkey()),
        &[&payer, &maker],
        recent_blockhash,
    );
    banks_client
        .process_transaction(transaction)
        .await
        .expect("initialize transaction should succeed");

    let fundraiser_account = banks_client
        .get_account(fundraiser_pda)
        .await
        .unwrap()
        .expect("fundraiser PDA should exist");
    assert_eq!(fundraiser_account.owner, program_id);
    assert_eq!(fundraiser_account.data.len(), 90);
    assert_eq!(&fundraiser_account.data[0..32], maker.pubkey().as_ref());
    assert_eq!(&fundraiser_account.data[32..64], mint.pubkey().as_ref());
    assert_eq!(
        u64::from_le_bytes(fundraiser_account.data[64..72].try_into().unwrap()),
        amount
    );
    assert_eq!(fundraiser_account.data[88], duration);
    assert_eq!(fundraiser_account.data[89], expected_bump);

    let vault_account = banks_client
        .get_account(vault)
        .await
        .unwrap()
        .expect("vault ATA should exist");
    assert_eq!(vault_account.owner, spl_token::id());
    let vault_state = TokenAccount::unpack(&vault_account.data).unwrap();
    assert_eq!(vault_state.mint, mint.pubkey());
    assert_eq!(vault_state.owner, fundraiser_pda);
}
