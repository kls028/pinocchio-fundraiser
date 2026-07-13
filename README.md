# Pinocchio SPL Token Fundraiser

A compact Solana fundraiser program for collecting SPL tokens. This project is based on [ASCorreia/anchor-fundraiser](https://github.com/ASCorreia/anchor-fundraiser) and rewrites its core flow using Pinocchio instead of Anchor.

Pinocchio provides a lightweight, zero-copy approach with minimal dependencies, which can reduce compute-unit usage and program binary size. It also exposes account validation, PDA signing, and cross-program invocations more directly than a higher-level framework.

---

## Overview

A maker creates a time-limited fundraiser for a selected classic SPL Token mint. Contributors deposit tokens into a vault controlled by the fundraiser PDA.

* If the target is reached, the maker can transfer the full vault balance to their token account.
* If the target is not reached before the fundraiser ends, contributors can reclaim their recorded contributions.
* A single contributor cannot provide more than 10% of the fundraising target.

### Program state

| Account       | PDA seeds                                  | Stored data                                                     |
| ------------- | ------------------------------------------ | --------------------------------------------------------------- |
| `Fundraiser`  | `["fundraiser", maker]`                    | Maker, mint, target, current amount, start time, duration, bump |
| `Contributor` | `["contributor", fundraiser, contributor]` | Contributor's cumulative deposited amount                       |
| Vault ATA     | Fundraiser PDA + mint                      | SPL tokens collected by the fundraiser                          |

### Instructions

| Discriminator | Instruction  | Behavior                                                                                                                                                            |
| ------------: | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
|           `0` | `initialize` | Creates the fundraiser PDA and its vault ATA. The target must be at least three whole tokens.                                                                       |
|           `1` | `contribute` | Creates or updates a contributor PDA and transfers tokens into the vault. Contributions must be at least one token and remain within the 10% per-contributor limit. |
|           `2` | `checker`    | If the target is met, transfers the vault balance to the maker and closes the fundraiser state account.                                                             |
|           `3` | `refund`     | After an unsuccessful fundraiser ends, returns the contributor's recorded amount and closes their contributor PDA.                                                  |

Instruction data uses little-endian integers:

```text
initialize: [0] + amount:u64 + duration_days:u8
contribute: [1] + amount:u64
checker:    [2]
refund:     [3]
```

---

## Project structure

```text
src/
├── lib.rs                 # Entrypoint and instruction routing
├── constants.rs           # Limits and time constants
├── error.rs               # Custom program errors
├── state/
│   ├── fundraiser.rs      # Fundraiser zero-copy state
│   └── contributor.rs     # Contributor zero-copy state
└── instructions/
    ├── initialize.rs
    ├── contribute.rs
    ├── checker.rs
    └── refund.rs

tests/
├── test_initialize.rs
├── test_contribute.rs
├── test_checker.rs
└── test_refund.rs
```

The program performs manual account validation and uses CPIs to the System Program, SPL Token Program, and Associated Token Account Program.

---

## Requirements

* Rust
* Solana CLI with `cargo build-sbf` and `cargo test-sbf`
* A local Solana wallet

The project currently uses Pinocchio `0.5.0` and Solana `1.18.x` test dependencies. Anchor is not required.

Verify the tools:

```bash
rustc --version
cargo --version
solana --version
```

---

## Run the tests

Run the complete integration test suite:

```bash
cargo test-sbf -- --nocapture
```

Run one instruction suite:

```bash
cargo test-sbf --test test_initialize -- --nocapture
cargo test-sbf --test test_contribute -- --nocapture
cargo test-sbf --test test_checker -- --nocapture
cargo test-sbf --test test_refund -- --nocapture
```

Use a single test thread when reading detailed runtime logs:

```bash
cargo test-sbf --test test_refund -- --nocapture --test-threads=1
```

---

## Build and deploy locally

A Solana program is not started like a normal executable. It is compiled to an SBF shared object, deployed to a cluster, and then invoked by client transactions.

Start a local validator in the first terminal:

```bash
solana-test-validator --reset
```

Configure and fund the local wallet in a second terminal:

```bash
solana config set --url localhost
solana airdrop 5
solana balance
```

Build and deploy the program:

```bash
cargo build-sbf

solana program deploy \
  target/deploy/pinocchio_fundraiser.so \
  --program-id target/deploy/pinocchio_fundraiser-keypair.json
```

Print and inspect the deployed program ID:

```bash
PROGRAM_ID=$(solana address -k target/deploy/pinocchio_fundraiser-keypair.json)

echo "$PROGRAM_ID"
solana program show "$PROGRAM_ID"
```

Deployment makes the on-chain program available, but it does not call `initialize`, `contribute`, `checker`, or `refund`. This repository currently uses the Rust integration tests as its client; a standalone CLI or frontend client is not included yet.

---

## Notes

* The current implementation targets the classic SPL Token Program, not Token-2022.
* Token amounts are passed in base units and depend on the mint's decimals.
* Tests run against the compiled SBF program through `solana-program-test`.
* The program is intended for learning low-level Solana account handling, PDAs, zero-copy state, and CPIs.

---

## Acknowledgements

* Original Anchor implementation: [ASCorreia/anchor-fundraiser](https://github.com/ASCorreia/anchor-fundraiser)
* Pinocchio: [anza-xyz/pinocchio](https://github.com/anza-xyz/pinocchio)
* Solana deployment guide: [Solana Program Deployment](https://solana.com/docs/programs/deploying)
