#!/usr/bin/env bash
# Build dependencies locally. No SDK files, game data or binary libraries are published.
set -euo pipefail
cd "$(dirname "$0")/.."
export VITASDK="${VITASDK:-/opt/vitasdk}"
export PATH="$VITASDK/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/.work/rust"
export CARGO_TARGET_ARMV7_SONY_VITA_NEWLIBEABIHF_LINKER="$VITASDK/bin/arm-vita-eabi-gcc"
export CC_armv7_sony_vita_newlibeabihf="$VITASDK/bin/arm-vita-eabi-gcc"
export AR_armv7_sony_vita_newlibeabihf="$VITASDK/bin/arm-vita-eabi-ar"
mkdir -p .work/deps/core .work/deps/vitaShaRK
python3 tools/verify-recovery.py engine/vendor/emote-recovery
cargo +nightly-2026-08-28 rustc --manifest-path engine/core/Cargo.toml --lib --release --locked \
  --no-default-features -Z build-std=std,panic_abort --target armv7-sony-vita-newlibeabihf \
  --crate-type staticlib --features gl-backend,gxm-native-renderer,gxm-text-epoch,gxm-menu-key-alias,gxm-builtin-effects,emote-recovery
cp .work/rust/armv7-sony-vita-newlibeabihf/release/libart3m1s_core.a .work/deps/core/
bash tools/build-tremor.sh
bash tools/build-ffmpeg.sh
bash tools/build-network.sh
cp -R engine/vendor/vitaShaRK/source .work/deps/vitaShaRK/
cp engine/vendor/vitaShaRK/Makefile .work/deps/vitaShaRK/
make -C .work/deps/vitaShaRK -j2 CFLAGS='-g -Wl,-q -O2 -ffast-math -mtune=cortex-a9 -mfpu=neon -ftree-vectorize -DDISABLE_SHACCCG_EXTENSIONS'
