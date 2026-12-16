set shell := ["bash", "-euo", "pipefail", "-c"]

gradle := 'gradle -p android --max-workers 4 -Pandroid.aapt2FromMavenOverride="$ANDROID_HOME/build-tools/36.0.0/aapt2"'

check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets --features pair --locked -- -D warnings
    cargo test --workspace --features pair --locked

native:
    bash scripts/native.sh

apk: native
    {{gradle}} :app:assembleRelease
    sha256sum android/app/build/outputs/apk/release/app-release-unsigned.apk

release: apk
    install -Dm644 android/app/build/outputs/apk/release/app-release-unsigned.apk target/release/ldk-pocket-arm64-unsigned.apk

bindings-test: native
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --locked --lib
    target=$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')
    export POCKET_HOST_LIB="$target/debug/libpocket.so"
    {{gradle}} :app:test

debug: native
    {{gradle}} :app:assembleDebug
    install -Dm644 android/app/build/outputs/apk/debug/app-debug.apk target/debug/ldk-pocket-arm64-debug.apk

regtest:
    #!/usr/bin/env bash
    set -euo pipefail
    manifest=$(cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu | python3 -c 'import json,sys;print(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"]=="ldk-server-client"))')
    server="$(dirname "$manifest")/../Cargo.toml"
    tools=$(cargo metadata --format-version 1 --no-deps --manifest-path "$server" | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')
    cargo build --manifest-path "$server" --locked -p ldk-server --config profile.dev.debug=0
    PATH="$tools/debug:$PATH" cargo test --locked --test regtest -- --ignored --nocapture

device-test-apk: native
    {{gradle}} :app:assembleDebug :app:assembleDebugAndroidTest

check-apks: debug release
    bash scripts/check-apk.sh

chain-test:
    python3 scripts/chain-test.py

tor-test:
    cargo test --locked --features tor --lib transport::live_tor -- --ignored --exact --nocapture

emulator-test:
    bash scripts/native.sh emulator
    {{gradle}} -PpocketEmulator=true :app:assembleDebug :app:assembleDebugAndroidTest
    bash scripts/emulator-test.sh
