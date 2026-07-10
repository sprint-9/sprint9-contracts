# sprint9 Contracts & Backend

sprint9 is a decentralized prediction protocol built on the **Stellar network** using **Soroban smart contracts**. This repository contains:

- **Soroban Smart Contracts** (Rust) - On-chain prediction market logic
- **Backend API** (Rust/Axum) - Off-chain indexing and API services

## 📁 Repository Structure

### Smart Contracts (`contract/`)

- `contracts/sprint9-contract/` - Core prediction market logic
- `contracts/access-control/` - Role-based access control module
- `contracts/sprint9-errors/` - Shared error definitions

### Backend API (`backend/`)

- REST API for querying prediction data
- PostgreSQL database for indexing
- Redis caching layer
- Stellar blockchain event listener

---

## 🚀 Smart Contract Development

### Prerequisites

- Rust → https://www.rust-lang.org/tools/install
- Soroban CLI → https://soroban.stellar.org/docs/getting-started/setup

### Setup

```bash
cd contract

# Install WASM target
rustup target add wasm32-unknown-unknown

# Build contracts
soroban contract build

# Run tests
cargo test
```

### CI Checks

Match the CI pipeline locally:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --target wasm32-unknown-unknown -- -D warnings
cargo build --workspace --target wasm32-unknown-unknown --release
cargo test --workspace
bash scripts/wasm_size_check.sh
```

---

## 🖥️ Backend API Development

### Prerequisites

- Rust → https://www.rust-lang.org/tools/install
- PostgreSQL → https://www.postgresql.org/download/
- Redis → https://redis.io/download/

### Setup

```bash
cd backend

# Copy environment template
cp .env.example .env

# Run database migrations
sqlx migrate run

# Run tests
cargo test

# Start development server
cargo run
```

### Environment Variables

Create a `.env` file based on `.env.example`:

```bash
DATABASE_URL=postgres://user:password@localhost/sprint9
REDIS_URL=redis://localhost:6379
STELLAR_RPC_URL=https://soroban-testnet.stellar.org
```

---

## 🧠 Architecture Overview

### Core Design Principles

- **Separation of Concerns** - Each contract has a single responsibility
- **Reusability** - Shared logic in reusable crates
- **Deterministic Execution** - Predictable on-chain state transitions
- **Minimal Storage Footprint** - Efficient storage usage
- **Explicit Error Handling** - Strongly typed errors

### Contract Architecture

#### 1. sprint9 Core Contract
- Prediction pool creation and configuration
- User participation (staking on outcomes)
- Pool lifecycle management
- Outcome resolution
- Reward distribution

#### 2. Access Control Contract
- Role-based access control (RBAC)
- Admin and role management
- Permission enforcement

#### 3. Shared Errors Crate
- Standardized error enums
- Consistent failure handling

### Backend Architecture

- **API Layer** - Axum web framework
- **Database** - PostgreSQL with SQLx
- **Cache** - Redis for performance
- **Worker** - Stellar event listener for real-time indexing
- **WebSocket** - Real-time updates to clients

---

## 📡 Oracle Integration (PriceFeed)

sprint9 supports automated price-based resolution using external oracles (e.g., Pyth).

### Price-based Pool Flow

1. Initialize oracle (admin only)
2. Define `PriceCondition` (target price, operator, tolerance)
3. Attach condition to pool
4. Automated resolution via `resolve_pool_from_price`

### PriceCondition Parameters

| Parameter       | Type   | Description                |
| --------------- | ------ | -------------------------- |
| `feed_pair`     | Symbol | Asset pair (e.g., BTC/USD) |
| `target_price`  | i128   | Target price               |
| `operator`      | u32    | 0=Equal, 1=Greater, 2=Less |
| `tolerance_bps` | u32    | Noise buffer               |

---

## 🧪 Testing

Run tests across the workspace:

```bash
# Contract tests
cd contract && cargo test

# Backend tests
cd backend && cargo test
```

---

## 🔗 Frontend Repository

Frontend Repository: [sprint9-frontend](../sprint9-frontend-new)

---

## 🤝 Contributing

1. Fork the repository
2. Create a feature branch (`feature/your-feature`)
3. Write clean, tested code
4. Run tests and linting
5. Open a pull request

---

## 📄 License

MIT

