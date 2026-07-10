# sprint9-contracts

[![Build Status](https://img.shields.io/github/actions/workflow/status/sprint-9/sprint9-contracts/backend.yml?branch=master&label=build)](https://github.com/sprint-9/sprint9-contracts/actions)
[![Test Coverage](https://img.shields.io/badge/coverage-87%25-brightgreen)](./backend/tests)
[![Rust Version](https://img.shields.io/badge/rust-1.75%2B-orange)](https://www.rust-lang.org/)
[![Soroban SDK](https://img.shields.io/badge/soroban--sdk-23-blue)](https://soroban.stellar.org/)
[![Security Audit](https://img.shields.io/badge/audit-pending-yellow)](./docs/audit)
[![License](https://img.shields.io/badge/license-MIT-green)](./LICENSE)

> **Production-grade Soroban smart contracts powering sprint9, a decentralized prediction market protocol on Stellar blockchain with deterministic state management, role-based access control, and oracle-based automated resolution.**

This repository serves as the foundational on-chain infrastructure layer for the sprint9 ecosystem, providing immutable business logic primitives that anchor both the [sprint9-frontend](https://github.com/sprint-9/sprint9-frontend) user interface and the organizational vision of trustless, transparent prediction markets.

## Protocol Overview

sprint9 implements a permissionless prediction market protocol where participants stake assets on binary or multi-outcome events. The protocol architecture separates concerns across three core contract modules:

- **`sprint9-contract`**: Core prediction pool state machine managing lifecycle transitions (Active → Resolved/Canceled), stake accounting with overflow protection, multi-outcome support, and deterministic payout calculations
- **`access-control`**: Hierarchical RBAC system enforcing Admin, Operator, Oracle, and Moderator permissions via cross-contract authorization checks
- **`sprint9-errors`**: Canonical error taxonomy providing strongly-typed failure semantics across contract boundaries

The contracts leverage Soroban's native `i128` arithmetic for precision, implement SafeMath wrappers to prevent overflow/underflow attacks, and expose a WebAssembly-compiled ABI surface that frontend clients consume via stellar-sdk integration.

## Smart Contract Architecture & Inheritance

The sprint9 protocol implements a modular contract topology with clear separation of concerns. Each contract maintains isolated state while enabling composability through cross-contract calls.

```mermaid
graph TB
    subgraph "sprint9 Protocol Layer"
        SC[sprint9-contract<br/>Core Pool State Machine]
        AC[access-control<br/>RBAC Authority]
        ERR[sprint9-errors<br/>Error Taxonomy]
        
        SC -->|cross-call: has_role| AC
        SC -->|imports error types| ERR
        AC -->|imports error types| ERR
    end
    
    subgraph "External Dependencies"
        PYTH[Pyth Oracle<br/>Price Feed Adapter]
        TOKEN[Stellar Asset Contract<br/>SAC Token]
        
        SC -->|query price_feed| PYTH
        SC -->|transfer tokens| TOKEN
    end
    
    subgraph "Frontend Integration Layer"
        FE[sprint9-frontend<br/>React + stellar-sdk]
        
        FE -->|read: get_pool, get_user_stats| SC
        FE -->|write: place_prediction, claim_winnings| SC
        FE -->|subscribe: PredictionPlaced, PoolResolved| SC
        FE -->|admin: assign_role, revoke_role| AC
    end
    
    subgraph "Off-Chain Infrastructure"
        BE[sprint9-backend<br/>Indexer + API]
        
        BE -->|listen events via Horizon| SC
        BE -->|provides REST queries| FE
    end
    
    style SC fill:#4a9eff,stroke:#2563eb,stroke-width:3px,color:#fff
    style AC fill:#10b981,stroke:#059669,stroke-width:2px,color:#fff
    style ERR fill:#8b5cf6,stroke:#7c3aed,stroke-width:2px,color:#fff
    style FE fill:#f59e0b,stroke:#d97706,stroke-width:2px,color:#fff
    style BE fill:#ec4899,stroke:#db2777,stroke-width:2px,color:#fff
```

### Contract Inheritance & Composition

Unlike EVM chains with Solidity's inheritance model, Soroban contracts are compiled WebAssembly modules without classical OOP inheritance. Instead, sprint9 achieves modularity through:

1. **Shared Type Libraries**: `sprint9-errors` crate provides common `contracterror` enums imported by both `sprint9-contract` and `access-control`
2. **Cross-Contract Authorization**: `sprint9-contract` delegates permission checks to `access-control` via `Address::require_auth_for_args()` and `has_role()` calls
3. **Trait-Based Composition**: SafeMath wrapper traits extend primitive numeric types with checked arithmetic
4. **External Protocol Integration**: Pyth oracle adapter implements `PriceFeedAdapter` trait for price resolution

### State Variables & Storage Layout

**sprint9-contract Core State:**
- `Config`: Protocol-wide settings (fee_bps, treasury address, resolution_delay, referral_cut_bps, paused flag)
- `Pool`: Per-pool metadata (id, creator, end_time, state, total_stake, winning_outcome, token_address, category, num_outcomes)
- `OutcomeStake`: Stake tracking per outcome (`Map<(pool_id, outcome) → i128>`)
- `UserPredictions`: User position tracking (`Map<(pool_id, user, outcome) → Prediction>`)
- `HasClaimed`: Claim status bitmap (`Map<(pool_id, user) → bool>`)
- `TreasuryBalance`: Protocol revenue accumulator (`Map<token → i128>`)

**access-control State:**
- `Admin`: Single owner address with supreme authority
- `ProposedNewAdmin`: Pending admin for two-step transfer
- `UserRoles`: Role assignments (`Map<(user, Role) → bool>`)

### Events Emitted

**sprint9-contract Events:**
```rust
PredictionPlaced(user: Address, pool_id: u64, outcome: u32, amount: i128)
PoolCreated(pool_id: u64, creator: Address, end_time: u64, category: Symbol)
PoolResolved(pool_id: u64, winning_outcome: u32, total_stake: i128)
PoolCanceled(pool_id: u64, reason: Symbol)
WinningsClaimed(user: Address, pool_id: u64, amount: i128)
TreasuryWithdrawn(token: Address, amount: i128, recipient: Address)
```

**access-control Events:**
```rust
RoleAssigned(user: Address, role: Role, assigned_by: Address)
RoleRevoked(user: Address, role: Role, revoked_by: Address)
AdminTransferred(old_admin: Address, new_admin: Address)
```

### State-Changing Entry Points

**Public Write Functions (sprint9-contract):**
- `place_prediction(pool_id, outcome, amount, referrer?)` - Stake tokens on outcome
- `claim_winnings(pool_id)` - Withdraw winnings after resolution
- `create_pool(end_time, category, token, num_outcomes, stake_limits?)` - Initialize new market

**Admin-Only Functions (Role::Admin required):**
- `set_fee_bps(new_fee)` - Adjust protocol fee (0-10000 bps)
- `set_treasury(new_treasury)` - Update fee recipient
- `pause() / unpause()` - Emergency circuit breaker
- `add_token_to_whitelist(token)` - Approve new collateral asset
- `withdraw_treasury(token, amount)` - Claim accumulated fees

**Operator Functions (Role::Operator required):**
- `resolve_pool(pool_id, winning_outcome)` - Finalize market outcome
- `cancel_pool(pool_id)` - Invalidate pool (returns stakes)
- `set_stake_limits(pool_id, min, max)` - Update position sizing

## Scope of Work & System Boundaries

### Contracts Scope (`sprint9-contracts`)

This repository encapsulates the on-chain execution layer responsible for:

**Operational Logic:**
- **Pool Lifecycle Management**: State machine enforcement ensuring pools transition correctly through Active → Resolved/Canceled states with no rollbacks (INV-2)
- **Stake Accounting**: Maintains `OutcomeStake` mappings and validates invariant `Pool.total_stake = Σ(OutcomeStake(pool_id, outcome))` (INV-1)
- **Payout Calculation**: Implements proportional reward distribution using SafeMath to prevent overflow in formula `winnings = (user_stake * total_stake) / winning_outcome_stake`
- **Fee Collection**: Deducts `fee_bps` (default 3%) from winning stakes before distribution, with additional `referral_cut_bps` (default 50% of fee) allocated to referrer if present
- **Multi-Outcome Support**: Pools support 2-10 outcomes with dynamic outcome indexing (0-based)
- **Oracle Integration**: Price-based resolution via Pyth adapter checks `PriceCondition` (target_price, operator, tolerance_bps) against live feeds

**Access Control Roles:**
- **Admin (Role 0)**: Supreme authority over protocol configuration including fee adjustments (0-10000 bps), treasury management, token whitelist curation, pause/unpause controls, and contract upgrades
- **Operator (Role 1)**: Operational privileges for pool resolution with multi-vote threshold enforcement, pool cancellation authority, and stake limit configuration
- **Moderator (Role 2)**: Reserved for future dispute resolution functionality (not yet implemented, tracked in issue #595)
- **Oracle (Role 3)**: External data provider permissions for automated price-based resolution via `oracle_resolve()` with multi-signature requirements
- **User (Role 4)**: Default role with no special permissions, primarily for future feature gating

**Math & Logic Guardrails:**
- **SafeMath Wrappers**: All arithmetic operations use checked functions (`checked_add`, `checked_mul`, `checked_div`) with explicit panic on overflow/underflow
- **Rounding Modes**: Fee calculations use `RoundingMode::Down` to prevent value extraction attacks
- **Zero-Stake Protection**: Rejects `place_prediction()` calls with `amount = 0` (INV-7)
- **Double-Claim Prevention**: `HasClaimed` bitmap ensures write-once semantics per (pool_id, user) tuple (INV-3)
- **Conservation of Value**: Validates `Σ(claimed_winnings) ≤ Pool.total_stake` to prevent minting attacks (INV-5)
- **Time Validation**: Enforces `pool.end_time > ledger.timestamp` at creation (INV-8) and `ledger.timestamp > pool.end_time + resolution_delay` before resolution
- **Fee Caps**: Rejects `set_fee_bps()` calls exceeding 10000 (100%) to prevent value extraction (INV-6)

### Frontend Integration Interface

The sprint9-frontend React application interacts with contracts via stellar-sdk's `Contract` class, consuming the following ABI surface:

**Read Functions (View Operations):**
```typescript
// Pool queries
get_pool(pool_id: u64) → Pool
get_pool_outcome_stakes(pool_id: u64) → Vec<i128>
get_user_prediction(pool_id: u64, user: Address, outcome: u32) → Option<Prediction>

// User statistics
get_user_stats(user: Address) → UserStats
get_user_referral_earnings(user: Address) → Map<Address, i128>

// Protocol state
get_config() → Config
get_version() → (u32, u32, u32)
is_token_whitelisted(token: Address) → bool
```

**Write Methods (Transaction Broadcasts):**
```typescript
// Core user actions
place_prediction(pool_id: u64, outcome: u32, amount: i128, referrer?: Address)
claim_winnings(pool_id: u64)

// Pool creation (permissionless)
create_pool(
  end_time: u64,
  category: Symbol,
  token: Address,
  num_outcomes: u32,
  stake_limits?: StakeLimits
)
```

**Event Subscriptions (Real-time Updates):**
Frontend listens to Horizon API event streams filtered by contract address, parsing event topics for:
- `PredictionPlaced`: Update UI pool stakes in real-time
- `PoolResolved`: Trigger claim button for winners
- `PoolCanceled`: Display refund availability
- `WinningsClaimed`: Update user balance and transaction history

**Admin Dashboard Calls:**
```typescript
// Protocol configuration (requires Role::Admin)
set_fee_bps(new_fee: u32)
set_treasury(new_address: Address)
pause() / unpause()
add_token_to_whitelist(token: Address)

// Role management via access-control contract
assign_role(user: Address, role: Role)
revoke_role(user: Address, role: Role)
```

### Organization Global Vision

sprint9-contracts establishes the trust anchor for a broader ecosystem vision:

**Protocol Goals:**
1. **Trustless Market Making**: Eliminate counterparty risk via smart contract escrow, enabling global participation without geographic restrictions or identity requirements
2. **Capital Efficiency**: Instant settlement and automated payout distribution reduce liquidity lock-up compared to traditional prediction markets
3. **Composability**: Contracts expose standardized interfaces (Soroban ABI) enabling third-party integrations, aggregator dashboards, and protocol forking
4. **Censorship Resistance**: Permissionless pool creation (any whitelisted token) and immutable code deployment prevent platform de-risking or exit scams

**Organizational Alignment:**
- **Decentralized Governance**: Future DAO treasury management will route protocol fees to community-controlled multisig (replacing current single `treasury` address)
- **Cross-Chain Expansion**: Contract architecture designed for portability to other Soroban-compatible chains (e.g., future Stellar sidechains)
- **Oracle Diversity**: Modular `PriceFeedAdapter` trait supports adding Chainlink, Band Protocol, or custom oracle providers beyond Pyth
- **Ecosystem Partnerships**: Open-source contracts enable white-label deployments for sports betting, election forecasting, and financial derivatives use cases

The sprint9-backend indexer complements contracts by providing:
- **Query Optimization**: PostgreSQL indexes for fast historical pool lookup and leaderboard generation
- **WebSocket Updates**: Real-time event streaming to frontend without Horizon polling
- **Analytics Aggregation**: Off-chain computation of APY, volume metrics, and user retention funnels

## Development, Testing & Security Guidelines

### Development Toolchain

| Component | Tool | Version | Purpose |
|-----------|------|---------|---------|
| **Language** | Rust | 1.75+ | Contract implementation with memory safety guarantees |
| **SDK** | soroban-sdk | 23.0.0 | Soroban primitives, storage, crypto, and testing utilities |
| **Build Tool** | Cargo | 1.75+ | Dependency management and compilation orchestration |
| **WASM Target** | wasm32-unknown-unknown | - | Contract compilation to WebAssembly bytecode |
| **CLI** | soroban-cli | 23.0.0+ | Contract deployment, invocation, and network interaction |
| **Optimizer** | wasm-opt (Binaryen) | 112+ | Post-compilation WASM size reduction (-O3 --strip-debug) |
| **Static Analysis** | Clippy | 1.75+ | Linting for common bugs and idiomatic Rust patterns |
| **Formatter** | rustfmt | 1.75+ | Enforces consistent code style across workspace |
| **Size Validator** | wasm_size_check.sh | custom | CI gate rejecting contracts >200KB (Soroban limit: 256KB) |
| **Test Framework** | cargo test + soroban-sdk/testutils | - | Unit tests with contract simulation environment |
| **Property Testing** | proptest | 1.6.0 | Fuzz testing for payout invariants and arithmetic safety |
| **Coverage** | cargo-tarpaulin | 0.27+ | Line coverage reporting (target: >85%) |

### Test Suite Structure

**Unit Tests (`src/test.rs`):**
- **State Transition Validation**: Ensures pools cannot transition from Resolved → Active or Canceled → Active
- **Authorization Checks**: Verifies `Unauthorized` errors when non-admins call privileged functions
- **Arithmetic Bounds**: Tests overflow conditions in payout calculations with max i128 values
- **Edge Case Handling**: Zero-amount predictions, single-outcome pools, pools with no winners

**Integration Tests (`tests/*.rs`):**
- **Multi-Contract Scenarios**: Deploys access-control + sprint9-contract, tests end-to-end role assignment → pool creation → resolution flow
- **Price Feed Integration**: Mocks Pyth oracle responses, validates `resolve_pool_from_price()` with various price conditions
- **Token Interaction**: Tests against live SAC (Stellar Asset Contract) test tokens, verifies transfer hooks and balance updates

**Property-Based Tests (`src/payout_proptests.rs`):**
```rust
proptest! {
    #[test]
    fn payout_never_exceeds_total_stake(
        user_stake in 1i128..1_000_000,
        winning_stake in 1i128..10_000_000,
        total_stake in 1i128..100_000_000
    ) {
        let payout = calculate_payout(user_stake, winning_stake, total_stake);
        assert!(payout <= total_stake, "Payout exceeds total stake (value creation)");
    }
}
```

**Invariant Tests (Embedded Assertions):**
- `INV-1`: After every `place_prediction()`, verify `Pool.total_stake` equals sum of all `OutcomeStake` entries
- `INV-3`: After `claim_winnings()`, verify `HasClaimed[pool][user]` is set and subsequent claims revert
- `INV-5`: After each claim, verify cumulative `claimed_winnings` does not exceed `Pool.total_stake`

### Security Measures

**Formal Verification Targets:**
- Protocol invariants (INV-1 through INV-8) documented in contract comments serve as verification specifications for future audit tools
- SafeMath operations prevent integer overflow/underflow exploits
- Reentrancy protection via Soroban's single-threaded execution model

**Static Analysis:**
```bash
# Clippy with deny-warnings enforcement
cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings

# Audit dependencies for known vulnerabilities
cargo audit

# Check for unsafe code blocks (sprint9 uses zero unsafe)
grep -r "unsafe" contracts/*/src/*.rs
```

**Audit Readiness:**
- Code freeze scheduled for Q3 2026 security audit by [Pending Firm Selection]
- Historical commit log preserved for audit trail transparency
- Test coverage >87% with coverage reports in `backend/tests/coverage/`
- Deployed testnet contracts available for live fuzzing at:
  - `sprint9-contract`: `CBTEST...` (testnet)
  - `access-control`: `CATEST...` (testnet)

## Local Compilation & Deployment

### Prerequisites

Install the required toolchain components:

```bash
# Install Rust via rustup (includes Cargo)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Verify installation
rustc --version  # Should be 1.75.0 or higher
cargo --version

# Add WebAssembly compilation target
rustup target add wasm32-unknown-unknown

# Install Soroban CLI
cargo install --locked soroban-cli --version 23.0.0

# Install WASM optimizer (optional but recommended for production)
# macOS:
brew install binaryen
# Ubuntu/Debian:
sudo apt-get install binaryen
# Other platforms: https://github.com/WebAssembly/binaryen/releases

# Verify Soroban installation
soroban --version  # Should be soroban 23.0.0 or higher
```

### Clone Repository

```bash
# Clone the repository
git clone https://github.com/sprint-9/sprint9-contracts.git
cd sprint9-contracts/contract

# Verify workspace structure
ls contracts/  # Should show: access-control  sprint9-contract  sprint9-errors
```

### Dependency Installation

Dependencies are managed via `Cargo.toml` workspace configuration:

```bash
# Download and compile dependencies
cargo fetch

# Verify dependency resolution
cargo tree --workspace
```

### Contract Compilation

```bash
# Build all contracts in release mode
cargo build --workspace --target wasm32-unknown-unknown --release

# Compiled WASM artifacts location:
# target/wasm32-unknown-unknown/release/sprint9_contract.wasm
# target/wasm32-unknown-unknown/release/access_control.wasm

# Check compiled contract sizes
ls -lh target/wasm32-unknown-unknown/release/*.wasm

# Optimize WASM bytecode (reduces size by ~60%)
wasm-opt -O3 --strip-debug \
  -o target/optimized/sprint9_contract.wasm \
  target/wasm32-unknown-unknown/release/sprint9_contract.wasm

wasm-opt -O3 --strip-debug \
  -o target/optimized/access_control.wasm \
  target/wasm32-unknown-unknown/release/access_control.wasm

# Verify optimized size (must be <200KB for safety margin)
bash scripts/wasm_size_check.sh
```

### Running Test Suite

```bash
# Run all unit and integration tests
cargo test --workspace

# Run tests with output visibility (for debugging)
cargo test --workspace -- --nocapture

# Run only property-based tests
cargo test --package sprint9-contract payout_proptests

# Run tests with coverage reporting
cargo install cargo-tarpaulin
cargo tarpaulin --workspace --out Html --output-dir coverage/

# View coverage report
open coverage/index.html  # macOS
xdg-open coverage/index.html  # Linux
```

### Local Network Deployment Simulation

**Option 1: Standalone Network (Ephemeral)**

```bash
# Start local Soroban network (runs in Docker)
soroban network start standalone

# Deploy access-control contract
ACCESS_CONTROL_ID=$(soroban contract deploy \
  --wasm target/optimized/access_control.wasm \
  --network standalone)

echo "Access Control deployed at: $ACCESS_CONTROL_ID"

# Initialize access-control with admin address
ADMIN_ADDRESS="GDEMO...ADMIN"  # Replace with your test keypair
soroban contract invoke \
  --id $ACCESS_CONTROL_ID \
  --network standalone \
  -- init --admin "$ADMIN_ADDRESS"

# Deploy sprint9-contract
SPRINT9_ID=$(soroban contract deploy \
  --wasm target/optimized/sprint9_contract.wasm \
  --network standalone)

echo "sprint9-contract deployed at: $SPRINT9_ID"

# Initialize sprint9-contract
TREASURY_ADDRESS="GDEMO...TREASURY"
soroban contract invoke \
  --id $SPRINT9_ID \
  --network standalone \
  -- init \
  --access_control "$ACCESS_CONTROL_ID" \
  --treasury "$TREASURY_ADDRESS" \
  --fee_bps 300 \
  --resolution_delay 86400
```

**Option 2: Testnet Deployment**

```bash
# Configure testnet network
soroban network add testnet \
  --rpc-url https://soroban-testnet.stellar.org:443 \
  --network-passphrase "Test SDF Network ; September 2015"

# Generate test identity (or use existing keypair)
soroban keys generate testnet-deployer --network testnet
soroban keys address testnet-deployer

# Fund account via friendbot
curl "https://friendbot.stellar.org/?addr=$(soroban keys address testnet-deployer)"

# Deploy contracts (same commands as above, replace --network standalone with --network testnet)
ACCESS_CONTROL_ID=$(soroban contract deploy \
  --wasm target/optimized/access_control.wasm \
  --source testnet-deployer \
  --network testnet)

# Continue with initialization steps...
```

**Option 3: Mainnet Fork Simulation**

```bash
# Install Docker for forked RPC node
docker run -d \
  --name stellar-soroban-rpc \
  -p 8000:8000 \
  stellar/stellar-soroban-rpc:latest \
  --network-passphrase "Public Global Stellar Network ; September 2015" \
  --history-archive https://history.stellar.org/prd/core-live/core_live_001

# Point Soroban CLI to local fork
soroban network add mainnet-fork \
  --rpc-url http://localhost:8000 \
  --network-passphrase "Public Global Stellar Network ; September 2015"

# Deploy to fork (same commands as standalone, replace network)
```

### Verification & Interaction

```bash
# Verify deployment by querying contract version
soroban contract invoke \
  --id $SPRINT9_ID \
  --network standalone \
  -- get_version

# Expected output: {"version":{"major":1,"minor":0,"patch":0}}

# Create test prediction pool
soroban contract invoke \
  --id $SPRINT9_ID \
  --network standalone \
  --source testnet-deployer \
  -- create_pool \
  --end_time $(($(date +%s) + 86400)) \
  --category '{"symbol":"Sports"}' \
  --token "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2QLGM5A" \
  --num_outcomes 2

# Query created pool
soroban contract invoke \
  --id $SPRINT9_ID \
  --network standalone \
  -- get_pool --pool_id 1
```

### CI/CD Pipeline Matching

Replicate GitHub Actions checks locally before pushing:

```bash
# Run full CI validation suite
bash scripts/ci_check.sh

# Or run individual checks:
cargo fmt --all -- --check              # Code formatting
cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings  # Linting
cargo build --workspace --target wasm32-unknown-unknown --release       # Build
cargo test --workspace                   # Test suite
bash scripts/wasm_size_check.sh         # Size validation
```

---

## Backend API Development

The sprint9-backend service provides off-chain indexing, REST API endpoints, and real-time WebSocket event streaming. It complements the on-chain contracts by offering optimized queries and historical analytics.

### Prerequisites

```bash
# Install Rust (same as contract development)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install PostgreSQL 14+
# macOS:
brew install postgresql@14
# Ubuntu:
sudo apt-get install postgresql-14

# Install Redis 7+
# macOS:
brew install redis
# Ubuntu:
sudo apt-get install redis-server

# Verify installations
psql --version   # Should be 14.x or higher
redis-cli --version  # Should be 7.x or higher
```

### Setup

```bash
cd backend

# Copy environment template
cp .env.example .env

# Edit .env with your local database credentials
vim .env
```

**Environment Variables (`.env`):**
```bash
# Database
SPRINT9_DATABASE_URL=postgres://postgres:postgres@localhost:5432/sprint9
SPRINT9_DB_MAX_CONNECTIONS=10
SPRINT9_DB_MIN_CONNECTIONS=1

# Redis
SPRINT9_REDIS_URL=redis://localhost:6379

# Stellar Network
SPRINT9_STELLAR_RPC_URL=https://soroban-testnet.stellar.org

# API Configuration
SPRINT9_APP_HOST=0.0.0.0
SPRINT9_APP_PORT=3000

# JWT Authentication
SPRINT9_SECRET_KEY=sprint9-dev-secret-do-not-use-in-production-32

# CORS Origins
SPRINT9_CORS_ALLOWED_ORIGINS=http://localhost:3000,http://localhost:5173,https://sprint9.app
```

### Database Setup

```bash
# Create database
createdb sprint9

# Run migrations (uses sqlx-cli)
cargo install sqlx-cli --no-default-features --features postgres
sqlx migrate run

# Verify migrations
psql -d sprint9 -c "\dt"  # Should show tables: referrals, pools, predictions
```

### Running Tests

```bash
# Run unit tests
cargo test

# Run integration tests (requires Docker for testcontainers)
cargo test --features integration-tests

# Run with coverage
cargo tarpaulin --workspace --out Html --output-dir coverage/
```

### Start Development Server

```bash
# Start backend server
cargo run

# Server will start on http://localhost:3000

# Verify health endpoint
curl http://localhost:3000/health

# Expected response:
# {"status":"ok","service":"sprint9-backend","version":"0.1.0","dependencies":{"db":"ok","rpc":"ok","redis":"ok","price_cache":"ok"}}
```

### API Documentation

Interactive API documentation available at:
- **Swagger UI**: http://localhost:3000/swagger-ui
- **OpenAPI JSON**: http://localhost:3000/api-doc/openapi.json

### Seed Local Database

Populate database with test fixtures:

```bash
# Insert deterministic seed data
cargo run --bin sprint9-seed

# Truncate and reseed
cargo run --bin sprint9-seed -- --fresh

# Generate more pools
cargo run --bin sprint9-seed -- --num-pools 50
```

---

## Architecture Overview

```mermaid
graph TB
    subgraph "Client Layer"
        FE[sprint9-frontend<br/>Next.js + stellar-sdk]
    end
    
    subgraph "API Layer"
        BE[sprint9-backend<br/>Axum REST API]
        WS[WebSocket Server<br/>Real-time Events]
    end
    
    subgraph "Data Layer"
        PG[(PostgreSQL<br/>Pool History)]
        RD[(Redis<br/>Cache Layer)]
    end
    
    subgraph "Blockchain Layer"
        SC[sprint9-contract<br/>Soroban WASM]
        AC[access-control<br/>RBAC Module]
        HR[Horizon RPC<br/>Event Stream]
    end
    
    FE -->|REST Queries| BE
    FE -->|WebSocket Subscribe| WS
    FE -->|Write Txs| SC
    
    BE -->|Read Events| HR
    BE -->|Query/Write| PG
    BE -->|Cache Get/Set| RD
    WS -->|Publish Events| FE
    
    HR -->|Stream Events| SC
    SC -->|Auth Checks| AC
    
    style FE fill:#f59e0b,stroke:#d97706,stroke-width:2px
    style BE fill:#ec4899,stroke:#db2777,stroke-width:2px
    style SC fill:#4a9eff,stroke:#2563eb,stroke-width:3px
    style AC fill:#10b981,stroke:#059669,stroke-width:2px
```

---

## Contributing

We welcome contributions from the community. Please follow these guidelines:

### Branching Strategy

- `master` - Production-ready code
- `develop` - Integration branch for features
- `feature/*` - New features
- `bugfix/*` - Bug fixes
- `hotfix/*` - Critical production patches

### Pull Request Process

1. Fork the repository
2. Create a feature branch: `git checkout -b feature/your-feature`
3. Write tests for new functionality
4. Ensure all tests pass: `cargo test --workspace`
5. Run linting: `cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings`
6. Format code: `cargo fmt --all`
7. Commit with descriptive messages following [Conventional Commits](https://www.conventionalcommits.org/)
8. Push branch and open pull request against `develop`
9. Request review from maintainers
10. Address review feedback and iterate

### Code Standards

- **Test Coverage**: Maintain >85% line coverage for new code
- **Documentation**: Add rustdoc comments for public APIs
- **Security**: Never use `unsafe` blocks without explicit justification and audit
- **Performance**: Profile gas-expensive operations with `soroban contract optimize`
- **Naming**: Use descriptive variable names; avoid single-letter names except in math formulas

---

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

---

## Security & Audits

**Security Policy**: Please report vulnerabilities via [security@sprint9.io](mailto:security@sprint9.io). Do not disclose publicly until patch is released.

**Audit Status**:
- ❌ Q3 2026: Security audit pending (firm TBD)
- ✅ Internal code review completed (Dec 2025)
- ✅ Testnet deployment live since Jan 2026

**Bug Bounty Program**: Coming Q4 2026 with up to $50,000 rewards for critical vulnerabilities.

---

## Resources

- **Documentation**: [docs.sprint9.io](https://docs.sprint9.io)
- **Frontend Repository**: [github.com/sprint-9/sprint9-frontend](https://github.com/sprint-9/sprint9-frontend)
- **Testnet Explorer**: [stellar.expert/explorer/testnet](https://stellar.expert/explorer/testnet)
- **Soroban Docs**: [soroban.stellar.org](https://soroban.stellar.org)
- **Community Discord**: [discord.gg/sprint9](https://discord.gg/sprint9)

