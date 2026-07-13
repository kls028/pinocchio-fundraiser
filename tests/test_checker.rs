use solana_program_test::{processor, ProgramTest, ProgramTestContext};
use solana_sdk::{
    account::Account,
    hash::Hash,
    instruction::{AccountMeta, Instruction},
    program_option::COption,
    program_pack::Pack,
    pubkey::Pubkey,
    rent::Rent,
    signature::{Keypair, Signer},
    system_program,
    transaction::Transaction,
};
use spl_token::state::{Account as TokenAccount, AccountState, Mint};
use std::{fmt::Debug, str::FromStr};

const FUNDRAISER_LEN: usize = 90;

struct CheckerFixture {
    context: ProgramTestContext,
    program_id: Pubkey,
    maker: Keypair,
    mint: Pubkey,
    fundraiser: Pubkey,
    vault: Pubkey,
    maker_ata: Pubkey,
    amount_to_raise: u64,
    vault_starting_balance: u64,
}

impl CheckerFixture {
    fn checker_transaction(&self, recent_blockhash: Hash) -> Transaction {
        let checker_ix = Instruction {
            program_id: self.program_id,
            accounts: vec![
                AccountMeta::new(self.maker.pubkey(), true),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.fundraiser, false),
                AccountMeta::new(self.vault, false),
                AccountMeta::new(self.maker_ata, false),
                AccountMeta::new_readonly(spl_token::id(), false),
                AccountMeta::new_readonly(system_program::id(), false),
                AccountMeta::new_readonly(spl_associated_token_account::id(), false),
            ],
            data: vec![2], // checker discriminator
        };

        Transaction::new_signed_with_payer(
            &[checker_ix],
            Some(&self.context.payer.pubkey()),
            &[&self.context.payer, &self.maker],
            recent_blockhash,
        )
    }
}

fn fundraiser_data(
    maker: Pubkey,
    mint: Pubkey,
    amount_to_raise: u64,
    current_amount: u64,
    bump: u8,
) -> Vec<u8> {
    let mut data = vec![0_u8; FUNDRAISER_LEN];
    data[0..32].copy_from_slice(maker.as_ref());
    data[32..64].copy_from_slice(mint.as_ref());
    data[64..72].copy_from_slice(&amount_to_raise.to_le_bytes());
    data[72..80].copy_from_slice(&current_amount.to_le_bytes());
    data[80..88].copy_from_slice(&0_i64.to_le_bytes());
    data[88] = 7;
    data[89] = bump;
    data
}

fn token_account_data(mint: Pubkey, owner: Pubkey, amount: u64) -> Vec<u8> {
    let state = TokenAccount {
        mint,
        owner,
        amount,
        delegate: COption::None,
        state: AccountState::Initialized,
        is_native: COption::None,
        delegated_amount: 0,
        close_authority: COption::None,
    };
    let mut data = vec![0_u8; TokenAccount::LEN];
    TokenAccount::pack(state, &mut data).unwrap();
    data
}

async fn setup_checker_fixture(vault_starting_balance: u64) -> CheckerFixture {
    let program_id =
        Pubkey::from_str("Eoiuq1dXvHxh6dLx3wh9gj8kSAUpga11krTrbfF5XYsC").unwrap();
    let maker = Keypair::new();
    let mint = Pubkey::new_unique();
    let decimals = 6_u8;
    let token_unit = 10_u64.pow(decimals as u32);
    let amount_to_raise = 100 * token_unit;

    let (fundraiser, bump) = Pubkey::find_program_address(
        &[b"fundraiser", maker.pubkey().as_ref()],
        &program_id,
    );
    let vault = spl_associated_token_account::get_associated_token_address_with_program_id(
        &fundraiser,
        &mint,
        &spl_token::id(),
    );
    let maker_ata = spl_associated_token_account::get_associated_token_address_with_program_id(
        &maker.pubkey(),
        &mint,
        &spl_token::id(),
    );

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

    let mint_state = Mint {
        mint_authority: COption::Some(Pubkey::new_unique()),
        supply: vault_starting_balance,
        decimals,
        is_initialized: true,
        freeze_authority: COption::None,
    };
    let mut mint_data = vec![0_u8; Mint::LEN];
    Mint::pack(mint_state, &mut mint_data).unwrap();
    program_test.add_account(
        mint,
        Account {
            lamports: Rent::default().minimum_balance(Mint::LEN),
            data: mint_data,
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );

    program_test.add_account(
        fundraiser,
        Account {
            lamports: Rent::default().minimum_balance(FUNDRAISER_LEN),
            data: fundraiser_data(
                maker.pubkey(),
                mint,
                amount_to_raise,
                vault_starting_balance,
                bump,
            ),
            owner: program_id,
            executable: false,
            rent_epoch: 0,
        },
    );

    program_test.add_account(
        vault,
        Account {
            lamports: Rent::default().minimum_balance(TokenAccount::LEN),
            data: token_account_data(mint, fundraiser, vault_starting_balance),
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );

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

    let context = program_test.start_with_context().await;

    CheckerFixture {
        context,
        program_id,
        maker,
        mint,
        fundraiser,
        vault,
        maker_ata,
        amount_to_raise,
        vault_starting_balance,
    }
}

async fn token_balance(context: &mut ProgramTestContext, address: Pubkey) -> u64 {
    let account = context
        .banks_client
        .get_account(address)
        .await
        .unwrap()
        .expect("token account should exist");
    TokenAccount::unpack(&account.data).unwrap().amount
}

fn assert_custom_error(error: impl Debug, expected_code: u32) {
    let message = format!("{error:?}");
    assert!(
        message.contains(&format!("Custom({expected_code})")),
        "expected custom program error {expected_code}, received: {message}"
    );
}

#[tokio::test]
async fn checker_transfers_entire_vault_to_maker_and_closes_fundraiser() {
    let mut fixture = setup_checker_fixture(100 * 10_u64.pow(6)).await;

    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.maker_ata)
            .await
            .unwrap()
            .is_none(),
        "maker ATA should not exist before checker"
    );

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.checker_transaction(blockhash);
    fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect("checker should succeed after reaching the target");

    assert_eq!(
        token_balance(&mut fixture.context, fixture.maker_ata).await,
        fixture.amount_to_raise
    );
    assert_eq!(token_balance(&mut fixture.context, fixture.vault).await, 0);
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.fundraiser)
            .await
            .unwrap()
            .is_none(),
        "fundraiser state account should be closed"
    );
}

#[tokio::test]
async fn checker_rejects_target_not_met_and_rolls_back_created_maker_ata() {
    let target = 100 * 10_u64.pow(6);
    let mut fixture = setup_checker_fixture(target - 1).await;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.checker_transaction(blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect_err("checker should reject a vault below the target");

    // FundraiserError::TargetNotMet = 0.
    assert_custom_error(error, 0);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.vault).await,
        fixture.vault_starting_balance
    );
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.maker_ata)
            .await
            .unwrap()
            .is_none(),
        "ATA creation must be rolled back with the failed transaction"
    );
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.fundraiser)
            .await
            .unwrap()
            .is_some(),
        "fundraiser must remain open after a failed checker call"
    );
}