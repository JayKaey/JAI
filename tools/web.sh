#!/bin/sh
# Builds his core for the TV's page and the phone's (`web/`) into `assets/core.wasm`. To be run after a change to how the
# core is drawn (a test in `src/satellite.rs` says when). The paths of the PC that builds it stay out of it. Needs `rustup target add wasm32-unknown-unknown` once.
set -e
cd "$(dirname "$0")/.."
(cd web && RUSTFLAGS="-C target-feature=+simd128,+bulk-memory --remap-path-prefix=$HOME=~" cargo build --release --target wasm32-unknown-unknown)
cp "${CARGO_TARGET_DIR:-web/target}/wasm32-unknown-unknown/release/jai_web.wasm" assets/core.wasm
cat src/fft.rs src/holo.rs src/holo_brain.rs src/holo_core.rs src/holo_kit.rs src/holo_mind.rs src/holo_motion.rs src/holo_theme.rs src/holo_voice.rs web/src/lib.rs | tr -d '\r' | sha256sum > assets/core.of
