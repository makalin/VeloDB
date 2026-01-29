# VELO (VeloDB)

![Build Status](https://img.shields.io/badge/build-passing-brightgreen) ![Language](https://img.shields.io/badge/language-Rust-orange) ![License](https://img.shields.io/badge/license-Apache_2.0-blue) ![Performance](https://img.shields.io/badge/latency-%3C1ms-purple)

> **The Zero-Latency Relational Engine.** > Built for the NVMe era. Engineered for the Edge.

---

## ⚡ What is Velo?

Velo is a modern, distributed SQL database written in **Rust**. It is designed to replace heavy legacy systems like PostgreSQL and MySQL in high-performance environments.

Unlike traditional databases designed for spinning hard drives, Velo assumes you are running on **NVMe SSDs** and multi-core CPUs. It strips away the bloat of buffer management and locking contention to deliver **millions of transactions per second** on a single node.

## 🚀 Key Features

* **Zero-Copy Architecture**: Uses [Apache Arrow](https://arrow.apache.org/) as the in-memory format. Data moves from disk to network to client without deserialization overhead.
* **Async-First I/O**: Built on `io_uring` for true asynchronous disk access, saturating modern NVMe bandwidth.
* **Dual-Engine (HTAP)**: 
    * *Hot Store*: A Log-Structured Merge (LSM) tree for instant writes.
    * *Cold Store*: A columnar Parquet-backed layout for lightning-fast analytical queries.
* **Wasm Procedures**: Write your logic in Rust, TS, or Python; run it inside the DB sandbox via WebAssembly.
* **AI-Ready**: Native vector search and embedding storage. `SELECT * FROM docs WHERE embedding <-> [0.1, 0.4...] LIMIT 5`.

## 🛠 Architecture

### The "Direct-Path" Protocol
Velo eliminates the "SQL Parse -> Plan -> Execute" overhead for hot queries. 
Clients can compile queries into a binary plan client-side (using the Velo SDK) and submit the raw execution plan to the engine, saving massive CPU cycles.

```rust
// Velo Rust SDK Example
let client = Velo::connect("velo://localhost:9000").await?;

// "Direct Mode" bypasses SQL parsing engine entirely
let result = client.fast_read("users", "id", 105).await?;

```

### Storage Engine: `Magma`

Velo uses a custom storage engine called **Magma**.

1. **WAL (Write Ahead Log)**: Written to disk via Direct I/O.
2. **MemTable**: Lock-free skip list in RAM.
3. **SSTable**: Once flushed, data is compressed using Zstd and blocked for CPU cache locality.

## 📦 Installation

**Using Cargo (Rust):**

```bash
cargo install velodb

```

**Using Docker:**

```bash
docker run -p 9000:9000 -v velo_data:/var/lib/velo velodb/core:latest

```

## 💻 Quick Start

Start the server:

```bash
velo-server --mode=standalone --data=/tmp/velo

```

Connect via the CLI:

```bash
velo-cli connect localhost

```

Run a query (Standard SQL + Vector extensions):

```sql
CREATE TABLE items (
    id UUID PRIMARY KEY,
    name TEXT,
    features VECTOR(128)
);

-- Insert with auto-generated embeddings (optional plugin)
INSERT INTO items (name, features) VALUES ('Gaming Mouse', embed('Gaming Mouse'));

-- Hybrid Query
SELECT name, price 
FROM items 
WHERE price < 100 
ORDER BY features <-> embed('Ergonomic') 
LIMIT 5;

```

## 🔮 Roadmap

* [x] Core Storage Engine (Magma)
* [x] SQL Parser (Postgres-compatible wire protocol)
* [ ] Distributed Raft Consensus
* [ ] Geo-Replication
* [ ] S3 Tiering (Offload old data to object storage automatically)

## 🤝 Contributing

We love open source! Velo is written in 100% safe Rust.
Check out `CONTRIBUTING.md` to get started with the codebase.

## 📜 License

Apache 2.0
