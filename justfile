_default:
    @just --list

# Build all crates
build:
    cargo build --workspace

# Build optimized release binaries
release:
    cargo build --workspace --release

# Run all tests
test:
    cargo test --workspace

# Run executable doc tests (builds debug binary first, then runs cram)
docs:
    cargo build --bin ticketry -q
    PATH="$(pwd)/target/debug:$PATH" cram docs/*.t

# Run the CLI
run *args:
    cargo run --bin ticketry -- {{args}}

# Install all binaries (CLI and MCP server) to ~/.cargo/bin
install:
    cargo install --path crates/ticketry-cli
    cargo install --path crates/ticketry-mcp

# Uninstall all binaries (CLI and MCP server) from ~/.cargo/bin
uninstall:
    cargo uninstall ticketry-cli || true
    cargo uninstall ticketry-mcp || true

# Run the MCP server
mcp:
    cargo run --bin ticketry-mcp

# Launch the TUI (via the CLI subcommand)
tui:
    cargo run --bin ticketry -- ui

# Run clippy and format check
check:
    cargo clippy --workspace -- -D warnings
    cargo fmt --all -- --check

# Format all code
fmt:
    cargo fmt --all

# Clean build artifacts
clean:
    cargo clean

# Initialize a new ticketry repo in the current directory
init:
    cargo run --bin ticketry -- init

# Install git hooks from .githooks/
install-hooks:
    git config core.hooksPath .githooks
