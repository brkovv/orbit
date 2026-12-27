#!/usr/bin/env bash
# Сборка Orbit в Git Bash: bash build.sh build --release
# ORBIT_RUST — папка с переносным Rust (cargo, rustup, mingw64). Без неё берётся обычный установленный cargo.
set -e
cd "$(dirname "$0")"
[ -f .rust ] && ORBIT_RUST="${ORBIT_RUST:-$(cat .rust)}"
if [ -n "$ORBIT_RUST" ]; then
  export RUSTUP_HOME="$ORBIT_RUST/rustup" CARGO_HOME="$ORBIT_RUST/cargo"
  U="$(cygpath "$ORBIT_RUST")"
  export PATH="$U/cargo/bin:$U/mingw64/bin:$PATH"
fi
# в готовый файл не попадают пути с этого компьютера
C="$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")"; H="$(cygpath -w "$PWD")"; R="$(cygpath -w "${RUSTUP_HOME:-$HOME/.rustup}")"
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$C=cargo"$'\x1f'"--remap-path-prefix=$H=orbit"$'\x1f'"--remap-path-prefix=$R=rustup"
export CARGO_INCREMENTAL=1
exec cargo "${@:-build}"
