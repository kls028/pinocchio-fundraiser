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
use spl_token::state::{
    Account as TokenAccount, AccountState, Mint,
};
use std::{fmt::Debug, str::FromStr};

const FUNDRAISER_CURRENT_AMOUNT_OFFSET: usize = 72;
const CONTRIBUTOR_AMOUNT_OFFSET: usize = 0;

struct Fixture {
    context: ProgramTestContext,
    program_id: Pubkey,
    contributor: Keypair,
    mint: Pubkey,
    fundraiser: Pubkey,
    contributor_pda: Pubkey,
    contributor_ata: Pubkey,
    vault: Pubkey,
    amount_to_raise: u64,
    contributor_starting_balance: u64,
}

impl Fixture {
    fn contribution_transaction(&self, amount: u64, recent_blockhash: Hash) -> Transaction {
        let mut instruction_data = Vec::with_capacity(9);
        instruction_data.push(1); // contribute discriminator
        instruction_data.extend_from_slice(&amount.to_le_bytes());

        let contribute_ix = Instruction {
            program_id: self.program_id,
            accounts: vec![
                AccountMeta::new(self.contributor.pubkey(), true),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.fundraiser, false),
                AccountMeta::new(self.contributor_pda, false),
                AccountMeta::new(self.contributor_ata, false),
                AccountMeta::new(self.vault, false),
                AccountMeta::new_readonly(spl_token::id(), false),
                AccountMeta::new_readonly(system_program::id(), false),
            ],
            data: instruction_data,
        };

        Transaction::new_signed_with_payer(
            &[contribute_ix],
            Some(&self.context.payer.pubkey()),
            &[&self.context.payer, &self.contributor],
            recent_blockhash,
        )
    }
}

async fn setup_fixture() -> Fixture {
    let program_id =
        Pubkey::from_str("Eoiuq1dXvHxh6dLx3wh9gj8kSAUpga11krTrbfF5XYsC").unwrap();
    let maker = Keypair::new();
    let contributor = Keypair::new();
    let mint = Pubkey::new_unique();

    let decimals = 6_u8;
    let token_unit = 10_u64.pow(decimals as u32);
    let amount_to_raise = 100 * token_unit;
    let contributor_starting_balance = 50 * token_unit;

    let (fundraiser, _) = Pubkey::find_program_address(
        &[b"fundraiser", maker.pubkey().as_ref()],
        &program_id,
    );
    let (contributor_pda, _) = Pubkey::find_program_address(
        &[
            b"contributor",
            fundraiser.as_ref(),
            contributor.pubkey().as_ref(),
        ],
        &program_id,
    );

    let vault = spl_associated_token_account::get_associated_token_address_with_program_id(
        &fundraiser,
        &mint,
        &spl_token::id(),
    );
    let contributor_ata =
        spl_associated_token_account::get_associated_token_address_with_program_id(
            &contributor.pubkey(),
            &mint,
            &spl_token::id(),
        );

    let mut program_test = ProgramTest::new("pinocchio_fundraiser", program_id, None);

    // The fundraiser is loaded from target/deploy as SBF. SPL programs are
    // executed as native processors, so ProgramTest must not search for their .so files.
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
        supply: contributor_starting_balance,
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

    let contributor_token_state = TokenAccount {
        mint,
        owner: contributor.pubkey(),
        amount: contributor_starting_balance,
        delegate: COption::None,
        state: AccountState::Initialized,
        is_native: COption::None,
        delegated_amount: 0,
        close_authority: COption::None,
    };
    let mut contributor_token_data = vec![0_u8; TokenAccount::LEN];
    TokenAccount::pack(contributor_token_state, &mut contributor_token_data).unwrap();
    program_test.add_account(
        contributor_ata,
        Account {
            lamports: Rent::default().minimum_balance(TokenAccount::LEN),
            data: contributor_token_data,
            owner: spl_token::id(),
            executable: false,
            rent_epoch: 0,
        },
    );

    for signer in [&maker, &contributor] {
        program_test.add_account(
            signer.pubkey(),
            Account {
                lamports: 5_000_000_000,
                data: vec![],
                owner: system_program::id(),
                executable: false,
                rent_epoch: 0,
            },
        );
    }

    let mut context = program_test.start_with_context().await;

    let mut initialize_data = Vec::with_capacity(10);
    initialize_data.push(0);
    initialize_data.extend_from_slice(&amount_to_raise.to_le_bytes());
    initialize_data.push(7); // duration in days

    let initialize_ix = Instruction {
        program_id,
        accounts: vec![
            AccountMeta::new(maker.pubkey(), true),
            AccountMeta::new_readonly(mint, false),
            AccountMeta::new(fundraiser, false),
            AccountMeta::new(vault, false),
            AccountMeta::new_readonly(system_program::id(), false),
            AccountMeta::new_readonly(spl_token::id(), false),
            AccountMeta::new_readonly(spl_associated_token_account::id(), false),
        ],
        data: initialize_data,
    };

    let recent_blockhash = context
        .banks_client
        .get_latest_blockhash()
        .await
        .expect("latest blockhash should be available");
    let initialize_transaction = Transaction::new_signed_with_payer(
        &[initialize_ix],
        Some(&context.payer.pubkey()),
        &[&context.payer, &maker],
        recent_blockhash,
    );
    context
        .banks_client
        .process_transaction(initialize_transaction)
        .await
        .expect("initialize should succeed in contribute test setup");

    Fixture {
        context,
        program_id,
        contributor,
        mint,
        fundraiser,
        contributor_pda,
        contributor_ata,
        vault,
        amount_to_raise,
        contributor_starting_balance,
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

async fn fundraiser_current_amount(fixture: &mut Fixture) -> u64 {
    let account = fixture
        .context
        .banks_client
        .get_account(fixture.fundraiser)
        .await
        .unwrap()
        .expect("fundraiser should exist");

    u64::from_le_bytes(
        account.data[FUNDRAISER_CURRENT_AMOUNT_OFFSET..FUNDRAISER_CURRENT_AMOUNT_OFFSET + 8]
            .try_into()
            .unwrap(),
    )
}

async fn contributor_recorded_amount(fixture: &mut Fixture) -> Option<u64> {
    let account = fixture
        .context
        .banks_client
        .get_account(fixture.contributor_pda)
        .await
        .unwrap()?;

    assert_eq!(account.owner, fixture.program_id);
    assert_eq!(account.data.len(), 8);
    Some(u64::from_le_bytes(
        account.data[CONTRIBUTOR_AMOUNT_OFFSET..CONTRIBUTOR_AMOUNT_OFFSET + 8]
            .try_into()
            .unwrap(),
    ))
}

fn assert_custom_error(error: impl Debug, expected_code: u32) {
    let message = format!("{error:?}");
    assert!(
        message.contains(&format!("Custom({expected_code})")),
        "expected custom program error {expected_code}, received: {message}"
    );
}

#[tokio::test]
async fn contribute_transfers_tokens_and_updates_both_state_accounts() {
    let mut fixture = setup_fixture().await;
    let token_unit = fixture.amount_to_raise / 100;
    let first_amount = 4 * token_unit;
    let second_amount = 6 * token_unit;

    for amount in [first_amount, second_amount] {
        let blockhash = fixture
            .context
            .banks_client
            .get_latest_blockhash()
            .await
            .unwrap();
        let transaction = fixture.contribution_transaction(amount, blockhash);
        fixture
            .context
            .banks_client
            .process_transaction(transaction)
            .await
            .expect("valid contribution should succeed");
    }

    let total = first_amount + second_amount;
    assert_eq!(token_balance(&mut fixture.context, fixture.vault).await, total);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance - total
    );
    assert_eq!(fundraiser_current_amount(&mut fixture).await, total);
    assert_eq!(contributor_recorded_amount(&mut fixture).await, Some(total));
}

#[tokio::test]
async fn contribute_rejects_amount_below_one_token_and_rolls_back_account_creation() {
    let mut fixture = setup_fixture().await;
    let token_unit = fixture.amount_to_raise / 100;
    let invalid_amount = token_unit - 1;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.contribution_transaction(invalid_amount, blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect_err("contribution below one token should fail");

    // FundraiserError::ContributionTooSmall = 3.
    assert_custom_error(error, 3);
    assert_eq!(token_balance(&mut fixture.context, fixture.vault).await, 0);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance
    );
    assert_eq!(fundraiser_current_amount(&mut fixture).await, 0);
    assert_eq!(contributor_recorded_amount(&mut fixture).await, None);
}

#[tokio::test]
async fn contribute_rejects_single_payment_above_ten_percent() {
    let mut fixture = setup_fixture().await;
    let max_contribution = fixture.amount_to_raise / 10;
    let invalid_amount = max_contribution + 1;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.contribution_transaction(invalid_amount, blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect_err("single contribution above 10% should fail");

    // FundraiserError::ContributionTooBig = 2.
    assert_custom_error(error, 2);
    assert_eq!(token_balance(&mut fixture.context, fixture.vault).await, 0);
    assert_eq!(fundraiser_current_amount(&mut fixture).await, 0);
    assert_eq!(contributor_recorded_amount(&mut fixture).await, None);
}

#[tokio::test]
async fn contribute_rejects_when_contributors_cumulative_total_exceeds_limit() {
    let mut fixture = setup_fixture().await;
    let token_unit = fixture.amount_to_raise / 100;
    let accepted_amount = 6 * token_unit;
    let rejected_amount = 5 * token_unit;

    let first_blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let first_transaction = fixture.contribution_transaction(accepted_amount, first_blockhash);
    fixture
        .context
        .banks_client
        .process_transaction(first_transaction)
        .await
        .expect("first contribution should succeed");

    let second_blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let second_transaction = fixture.contribution_transaction(rejected_amount, second_blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(second_transaction)
        .await
        .expect_err("cumulative contribution above 10% should fail");

    // FundraiserError::MaximumContributionsReached = 4.
    assert_custom_error(error, 4);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.vault).await,
        accepted_amount
    );
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance - accepted_amount
    );
    assert_eq!(
        fundraiser_current_amount(&mut fixture).await,
        accepted_amount
    );
    assert_eq!(
        contributor_recorded_amount(&mut fixture).await,
        Some(accepted_amount)
    );
}