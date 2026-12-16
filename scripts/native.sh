#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
ndk="$ANDROID_HOME/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin"
target_triple=aarch64-linux-android
abi=arm64-v8a
if [[ ${1:-} == emulator ]]; then
    target_triple=x86_64-linux-android
    abi=x86_64
    export CC_x86_64_linux_android="$ndk/x86_64-linux-android30-clang"
    export AR_x86_64_linux_android="$ndk/llvm-ar"
    export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$CC_x86_64_linux_android"
fi
export CC_aarch64_linux_android="$ndk/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$ndk/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
out=android/app/build/pocket
target=$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import sys,json;print(json.load(sys.stdin)["target_directory"])')
cargo build --locked --features tor --target "$target_triple" --release --lib
lib="$target/$target_triple/release/libpocket.so"
install -Dm755 "$lib" "$out/native/$abi/libpocket.so"
cargo run --locked --features bindings --bin bindgen -- generate --library "$lib" --language kotlin --out-dir "$out/kotlin" --no-format
