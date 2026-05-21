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

# Run the CLI
run *args:
    cargo run --bin ticketry -- {{args}}

# Install all binaries (CLI, MCP server, TUI) to ~/.cargo/bin
install:
    cargo install --path crates/ticketry-cli
    cargo install --path crates/ticketry-mcp
    cargo install --path crates/ticketry-tui

# Run the MCP server
mcp:
    cargo run --bin ticketry-mcp

# Run the TUI
tui:
    cargo run --bin ticketry-tui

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
