# Building OpenDeck AKP05 Plugin

## Prerequisites

### All Platforms
- Rust 1.87+ with nightly toolchain
- [just](https://just.systems) command runner

### Linux
```bash
sudo pacman -S just mingw-w64-gcc mingw-w64-binutils
rustup target add x86_64-pc-windows-gnu
rustup target add x86_64-unknown-linux-gnu
```

### macOS
```bash
brew install just
# Docker is required for cross-compilation
```

## Quick Build (macOS only)

For local testing on macOS:

```bash
cargo +nightly build
./package_mac.sh
```

This creates `opendeck-akp05.opendeck` in the current directory.

## Full Multi-Platform Build

To build for all platforms (Linux, macOS, Windows):

### 1. Prepare Docker environment (first time only)
```bash
just prepare
```

### 2. Build release package
```bash
just package
```

This will:
1. Build for Linux (x86_64-unknown-linux-gnu)
2. Build for macOS (universal2-apple-darwin) via Docker
3. Build for Windows (x86_64-pc-windows-gnu)
4. Create a complete plugin ZIP in `build/opendeck-akp05.plugin.zip`

## Development

### Run debug tool
```bash
cargo +nightly run --bin debug_raw
```

### Clean build artifacts
```bash
just clean
```

## Notes

- The macOS build uses Docker with `cargo-zigbuild` for cross-compilation
- Windows builds require mingw-w64 toolchain
- Linux builds are straightforward with the standard Rust toolchain
