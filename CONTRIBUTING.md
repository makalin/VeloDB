# Contributing to VeloDB

Thank you for your interest in contributing to Velo (VeloDB). The project is written in 100% safe Rust.

## Development setup

1. **Prerequisites**: Rust toolchain (stable, 1.70+).
   ```bash
   rustup update stable
   ```

2. **Clone and build**:
   ```bash
   git clone https://github.com/your-org/VeloDB.git
   cd VeloDB
   cargo build
   ```

3. **Run tests**:
   ```bash
   cargo test
   ```

## Project layout

- `crates/velo-core` — Magma storage engine, wire protocol, catalog, and query engine.
- `crates/velo-server` — Server binary (`velo-server`).
- `crates/velo-cli` — CLI client (`velo-cli`).

## Code style

- Format with `cargo fmt`.
- Lint with `cargo clippy`.
- Follow standard Rust naming and documentation conventions.

## Submitting changes

1. Open an issue or pick an existing one.
2. Fork the repo, create a branch, and make your changes.
3. Ensure `cargo test` and `cargo clippy` pass.
4. Open a pull request with a clear description of the change.

## License

By contributing, you agree that your contributions will be licensed under the Apache 2.0 license.
