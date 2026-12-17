#!/bin/bash
# Build the full desktop with the CPU renderer without modifying any user profile.
set -euo pipefail
cd "$(dirname "$0")"
engine=../experiments/rust-terminal/desktop
cargo build --release --locked --bins --target-dir target
cargo build --release --locked --manifest-path "$engine/Cargo.toml" --target-dir "$engine/target"
install -m755 "$engine/target/release/libllamp_screen.so" target/release/llamp_screen.so.new
mv target/release/llamp_screen.so.new target/release/llamp_screen.so
