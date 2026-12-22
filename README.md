# Rust Workspace Starter

A clean, idiomatic multi-crate Rust workspace template with shared dependencies, structured error handling, tracing, and CLI boilerplate.

## Project Structure

```text
.
├── Cargo.toml              # Workspace manifest & shared dependency versions
├── README.md
└── crates/
    ├── core/               # Library crate (domain logic, types, errors)
    │   ├── Cargo.toml
    │   └── src/
    │       ├── error.rs
    │       └── lib.rs
    └── cli/                # Binary crate (CLI entrypoint, logging setup)
        ├── Cargo.toml
        └── src/
            └── main.rs
```

## Quick Start

```bash
# Check the entire workspace
cargo check --workspace

# Run tests across all crates
cargo test --workspace

# Run the CLI binary
cargo run -p workspace-cli -- greet --name "Ferris"
```
