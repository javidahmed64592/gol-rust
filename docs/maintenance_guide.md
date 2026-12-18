# Software Maintenance Guide

How to set up a development environment for this project.

## Requirements

- [Rust](https://rustup.rs/), the latest stable version
- A GPU that supports Vulkan, Metal or DirectX 12
- [cargo-deny](https://embarkstudios.github.io/cargo-deny/), to check dependencies: `cargo install --locked cargo-deny`
- [dist](https://axodotdev.github.io/cargo-dist), only needed to change how releases are built

## Running

```sh
cargo run --release
```

Settings are read from `gol.toml` in the folder you run it from, when you start it. Without the file, it uses the defaults in `src/config.rs`. To see `wgpu`'s validation messages:

```sh
RUST_LOG=wgpu=warn cargo run
```

## Testing, Linting and Formatting

CI runs these on every pull request:

```sh
# Check dependencies' licences and known vulnerabilities
cargo deny check

# Format code (add --check to only report problems)
cargo fmt

# Lint code
cargo clippy --all-targets -- -D warnings

# Run tests
cargo test
```

## Building Documentation

```sh
cargo doc --no-deps --open
```

This guide is part of the documentation. Its source is `docs/maintenance_guide.md`.

## Changing the Release Workflow

`.github/workflows/release.yml` is generated, so don't edit it by hand. Change `dist-workspace.toml`, then run:

```sh
dist generate
```
