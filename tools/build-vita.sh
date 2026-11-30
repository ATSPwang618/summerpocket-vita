#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export VITASDK="${VITASDK:-/opt/vitasdk}"
export PATH="$VITASDK/bin:$PATH"
mkdir -p .work/build release
g++ -std=c++17 -DDIRECT_SUMMER_POCKETS=1 -Iengine/vita/src tests/boot_test.cpp -o .work/build/boot-test
.work/build/boot-test
cmake -S . -B .work/build -DCMAKE_BUILD_TYPE=Release
cmake --build .work/build -j"${SPRB_JOBS:-2}"
cp .work/build/summerpocket-vita.vpk release/summerpocket-vita.vpk
cp .work/build/summerpocket_vita.self release/eboot.bin
python3 tools/verify-package.py
