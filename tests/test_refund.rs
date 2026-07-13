use solana_program_test::{processor, ProgramTest, ProgramTestContext};
use solana_sdk::{
    account::Account,
    clock::Clock,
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
const CONTRIBUTOR_LEN: usize = 8;
const FUNDRAISER_CURRENT_AMOUNT_OFFSET: usize = 72;
const TEST_NOW: i64 = 1_800_000_000;
const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Clone, Copy)]
enum RefundScenario {
    EndedBelowTarget,
    NotEnded,
    EndedTargetMet,
}

struct RefundFixture {
    context: ProgramTestContext,
    program_id: Pubkey,
    contributor: Keypair,
    maker: Keypair,
    mint: Pubkey,
    fundraiser: Pubkey,
    contributor_pda: Pubkey,
    contributor_ata: Pubkey,
    vault: Pubkey,
    amount_to_raise: u64,
    amount_to_refund: u64,
    contributor_starting_balance: u64,
    vault_starting_balance: u64,
}

impl RefundFixture {
    fn refund_transaction(&self, recent_blockhash: Hash) -> Transaction {
        let refund_ix = Instruction {
            program_id: self.program_id,
            accounts: vec![
                AccountMeta::new(self.contributor.pubkey(), true),
                AccountMeta::new_readonly(self.maker.pubkey(), false),
                AccountMeta::new_readonly(self.mint, false),
                AccountMeta::new(self.fundraiser, false),
                AccountMeta::new(self.contributor_pda, false),
                AccountMeta::new(self.contributor_ata, false),
                AccountMeta::new(self.vault, false),
                AccountMeta::new_readonly(spl_token::id(), false),
                AccountMeta::new_readonly(system_program::id(), false),
            ],
            data: vec![3], // refund discriminator
        };

        Transaction::new_signed_with_payer(
            &[refund_ix],
            Some(&self.context.payer.pubkey()),
            &[&self.context.payer, &self.contributor],
            recent_blockhash,
        )
    }
}

fn fundraiser_data(
    maker: Pubkey,
    mint: Pubkey,
    amount_to_raise: u64,
    current_amount: u64,
    time_started: i64,
    duration: u8,
    bump: u8,
) -> Vec<u8> {
    let mut data = vec![0_u8; FUNDRAISER_LEN];
    data[0..32].copy_from_slice(maker.as_ref());
    data[32..64].copy_from_slice(mint.as_ref());
    data[64..72].copy_from_slice(&amount_to_raise.to_le_bytes());
    data[72..80].copy_from_slice(&current_amount.to_le_bytes());
    data[80..88].copy_from_slice(&time_started.to_le_bytes());
    data[88] = duration;
    data[89] = bump;
    data
}

fn contributor_data(amount: u64) -> Vec<u8> {
    amount.to_le_bytes().to_vec()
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

async fn setup_refund_fixture(scenario: RefundScenario) -> RefundFixture {
    let program_id =
        Pubkey::from_str("Eoiuq1dXvHxh6dLx3wh9gj8kSAUpga11krTrbfF5XYsC").unwrap();
    let contributor = Keypair::new();
    let maker = Keypair::new();
    let mint = Pubkey::new_unique();

    let decimals = 6_u8;
    let token_unit = 10_u64.pow(decimals as u32);
    let amount_to_raise = 100 * token_unit;
    let amount_to_refund = 10 * token_unit;
    let contributor_starting_balance = 3 * token_unit;

    let (time_started, duration, vault_starting_balance, current_amount) = match scenario {
        RefundScenario::EndedBelowTarget => (
            TEST_NOW - 2 * SECONDS_PER_DAY,
            1,
            amount_to_refund,
            amount_to_refund,
        ),
        RefundScenario::NotEnded => (
            TEST_NOW,
            7,
            amount_to_refund,
            amount_to_refund,
        ),
        RefundScenario::EndedTargetMet => (
            TEST_NOW - 2 * SECONDS_PER_DAY,
            1,
            amount_to_raise,
            amount_to_raise,
        ),
    };

    let (fundraiser, bump) = Pubkey::find_program_address(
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
    program_test.prefer_bpf(false);
    program_test.add_program(
        "spl_token",
        spl_token::id(),
        processor!(spl_token::processor::Processor::process),
    );

    let mint_state = Mint {
        mint_authority: COption::Some(Pubkey::new_unique()),
        supply: vault_starting_balance + contributor_starting_balance,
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
                current_amount,
                time_started,
                duration,
                bump,
            ),
            owner: program_id,
            executable: false,
            rent_epoch: 0,
        },
    );

    program_test.add_account(
        contributor_pda,
        Account {
            lamports: Rent::default().minimum_balance(CONTRIBUTOR_LEN),
            data: contributor_data(amount_to_refund),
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
        contributor_ata,
        Account {
            lamports: Rent::default().minimum_balance(TokenAccount::LEN),
            data: token_account_data(
                mint,
                contributor.pubkey(),
                contributor_starting_balance,
            ),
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

    let context = program_test.start_with_context().await;
    context.set_sysvar(&Clock {
        slot: 1,
        epoch_start_timestamp: TEST_NOW,
        epoch: 0,
        leader_schedule_epoch: 0,
        unix_timestamp: TEST_NOW,
    });

    RefundFixture {
        context,
        program_id,
        contributor,
        maker,
        mint,
        fundraiser,
        contributor_pda,
        contributor_ata,
        vault,
        amount_to_raise,
        amount_to_refund,
        contributor_starting_balance,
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

async fn fundraiser_current_amount(fixture: &mut RefundFixture) -> u64 {
    let account = fixture
        .context
        .banks_client
        .get_account(fixture.fundraiser)
        .await
        .unwrap()
        .expect("fundraiser should still exist");
    u64::from_le_bytes(
        account.data[FUNDRAISER_CURRENT_AMOUNT_OFFSET..FUNDRAISER_CURRENT_AMOUNT_OFFSET + 8]
            .try_into()
            .unwrap(),
    )
}

fn assert_custom_error(error: impl Debug, expected_code: u32) {
    let message = format!("{error:?}");
    assert!(
        message.contains(&format!("Custom({expected_code})")),
        "expected custom program error {expected_code}, received: {message}"
    );
}

#[tokio::test]
async fn refund_returns_tokens_updates_fundraiser_and_closes_contributor_record() {
    let mut fixture = setup_refund_fixture(RefundScenario::EndedBelowTarget).await;

    let contributor_lamports_before = fixture
        .context
        .banks_client
        .get_account(fixture.contributor.pubkey())
        .await
        .unwrap()
        .unwrap()
        .lamports;
    let contributor_record_lamports = fixture
        .context
        .banks_client
        .get_account(fixture.contributor_pda)
        .await
        .unwrap()
        .unwrap()
        .lamports;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.refund_transaction(blockhash);
    fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect("refund should succeed after an unsuccessful fundraiser ends");

    assert_eq!(token_balance(&mut fixture.context, fixture.vault).await, 0);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance + fixture.amount_to_refund
    );
    assert_eq!(fundraiser_current_amount(&mut fixture).await, 0);
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.contributor_pda)
            .await
            .unwrap()
            .is_none(),
        "contributor record should be closed after refund"
    );

    let contributor_lamports_after = fixture
        .context
        .banks_client
        .get_account(fixture.contributor.pubkey())
        .await
        .unwrap()
        .unwrap()
        .lamports;
    assert_eq!(
        contributor_lamports_after,
        contributor_lamports_before + contributor_record_lamports,
        "rent from the closed contributor record should return to contributor"
    );
}

#[tokio::test]
async fn refund_rejects_before_fundraiser_end_and_preserves_all_state() {
    let mut fixture = setup_refund_fixture(RefundScenario::NotEnded).await;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.refund_transaction(blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect_err("refund before the fundraiser end should fail");

    // FundraiserError::FundraiserNotEnded = 5.
    assert_custom_error(error, 5);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.vault).await,
        fixture.vault_starting_balance
    );
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance
    );
    assert_eq!(
        fundraiser_current_amount(&mut fixture).await,
        fixture.amount_to_refund
    );
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.contributor_pda)
            .await
            .unwrap()
            .is_some(),
        "contributor record must remain after a rejected refund"
    );
}

#[tokio::test]
async fn refund_rejects_when_target_was_met_and_preserves_all_state() {
    let mut fixture = setup_refund_fixture(RefundScenario::EndedTargetMet).await;

    let blockhash = fixture
        .context
        .banks_client
        .get_latest_blockhash()
        .await
        .unwrap();
    let transaction = fixture.refund_transaction(blockhash);
    let error = fixture
        .context
        .banks_client
        .process_transaction(transaction)
        .await
        .expect_err("refund should fail when the target was met");

    // FundraiserError::TargetMet = 1.
    assert_custom_error(error, 1);
    assert_eq!(
        token_balance(&mut fixture.context, fixture.vault).await,
        fixture.amount_to_raise
    );
    assert_eq!(
        token_balance(&mut fixture.context, fixture.contributor_ata).await,
        fixture.contributor_starting_balance
    );
    assert_eq!(
        fundraiser_current_amount(&mut fixture).await,
        fixture.amount_to_raise
    );
    assert!(
        fixture
            .context
            .banks_client
            .get_account(fixture.contributor_pda)
            .await
            .unwrap()
            .is_some(),
        "contributor record must remain when target was met"
    );
}