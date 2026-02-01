# VELO (VeloDB)

![Build Status](https://img.shields.io/badge/build-passing-brightgreen) ![Language](https://img.shields.io/badge/language-Rust-orange) ![License](https://img.shields.io/badge/license-Apache_2.0-blue) ![Performance](https://img.shields.io/badge/latency-%3C1ms-purple)

> **The Zero-Latency Relational Engine.** Built for the NVMe era. Engineered for the Edge.

---

## ⚡ What is Velo?

Velo is a modern SQL database written in **Rust**. It is designed for high-performance environments with **Magma**, a custom LSM-style storage engine (WAL + MemTable + SSTable).

Unlike traditional databases built for spinning disks, Velo assumes **NVMe SSDs** and multi-core CPUs. It strips away buffer-management bloat to deliver low-latency reads and writes on a single node.

## 🚀 Key Features

* **Magma Storage Engine**: WAL (write-ahead log), in-memory MemTable, and Zstd-compressed SSTables for durable, fast storage.
* **SQL Support**: CREATE TABLE, INSERT, SELECT (with WHERE, ORDER BY, LIMIT), UPDATE, DELETE.
* **Direct-Path (FastRead)**: Bypass SQL parsing for hot lookups — read a row by table and key over the wire.
* **Catalog Persistence**: Table schemas saved to disk; tables survive server restarts.
* **CLI + Status Tool**: Interactive REPL with `\dt`, `\d`, `\q`; `velo-status` for health and table list.

## 🛠 Architecture

### Wire Protocol

Length-prefixed JSON over TCP: **Query** (SQL string), **FastRead** (table + key), **ListTables**, **DescribeTable**, **Ping**.

```rust
// FastRead bypasses SQL parsing
let result = client.fast_read("users", "id", "105").await?;
```

### Storage Engine: Magma

1. **WAL**: Append-only log; records replayed on startup.
2. **MemTable**: In-memory BTreeMap; mutable before flush.
3. **SSTable**: Sorted, Zstd-compressed blocks on disk; merged with MemTable on read.

### Project Layout

| Crate        | Description                    |
|-------------|--------------------------------|
| `velo-core` | Engine, Magma, catalog, protocol, server lib |
| `velo-server` | Database server binary        |
| `velo-cli`  | CLI client (REPL + one-shot SQL) |
| `velo-status` | Server liveness + table list  |

## 📦 Installation

**From source (Cargo workspace):**

```bash
git clone https://github.com/your-org/VeloDB.git
cd VeloDB
cargo build --release
```

Binaries: `target/release/velo-server`, `target/release/velo-cli`, `target/release/velo-status`.

**Install individual tools:**

```bash
cargo install --path crates/velo-server
cargo install --path crates/velo-cli
cargo install --path crates/velo-status
```

## 💻 Quick Start

**1. Start the server:**

```bash
velo-server --data=/tmp/velo --bind=0.0.0.0:9000
```

**2. Connect with the CLI (interactive REPL):**

```bash
velo-cli localhost --port 9000
```

At the `velo>` prompt:

* `\dt` — list tables  
* `\d <table>` — describe table columns  
* `\q` — quit  
* `\?` — help  

**3. Run SQL (one-shot):**

```bash
velo-cli localhost -q "CREATE TABLE items (id INT PRIMARY KEY, name TEXT)"
velo-cli localhost -q "INSERT INTO items VALUES (1, 'Gaming Mouse')"
velo-cli localhost -q "SELECT * FROM items WHERE id = 1"
velo-cli localhost -q "UPDATE items SET name = 'Pro Mouse' WHERE id = 1"
velo-cli localhost -q "DELETE FROM items WHERE id = 1"
```

**4. Check server status:**

```bash
velo-status localhost --port 9000
velo-status localhost -t   # include table list
```

## 📋 Supported SQL

| Statement   | Notes                                      |
|------------|--------------------------------------------|
| CREATE TABLE | Columns + optional PRIMARY KEY            |
| INSERT     | VALUES only                                |
| SELECT     | FROM one table; WHERE (col = value); ORDER BY; LIMIT |
| UPDATE     | SET col = value; WHERE (col = value)       |
| DELETE     | FROM table; optional WHERE (col = value)   |

Catalog is stored in `data_dir/catalog.json` and loaded on startup.

## 🔮 Roadmap

* [x] Core Storage Engine (Magma)
* [x] SQL (CREATE, INSERT, SELECT, UPDATE, DELETE)
* [x] Catalog persistence
* [x] CLI REPL and velo-status
* [x] FastRead (direct key read)
* [ ] Postgres wire protocol
* [ ] Distributed Raft consensus
* [ ] Geo-replication
* [ ] S3 tiering

## 🤝 Contributing

Velo is written in 100% safe Rust. See `CONTRIBUTING.md` for setup and guidelines.

## 📜 License

Apache 2.0
