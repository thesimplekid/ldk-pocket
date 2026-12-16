#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tools="$ANDROID_HOME/build-tools/36.0.0"
debug=target/debug/ldk-pocket-arm64-debug.apk
release=target/release/ldk-pocket-arm64-unsigned.apk
"$tools/apksigner" verify --verbose "$debug"
for apk in "$debug" "$release"; do
    "$tools/zipalign" -c -P 16 4 "$apk"
    unzip -p "$apk" lib/arm64-v8a/libpocket.so | cmp - android/app/build/pocket/native/arm64-v8a/libpocket.so
    unzip -Z1 "$apk" lib/arm64-v8a/libjnidispatch.so
    permissions=$("$tools/aapt2" dump permissions "$apk")
    printf '%s\n' "$permissions"
    python3 - "$apk" "$permissions" <<'PY'
import re
import sys
from zipfile import ZipFile

allowed = {"android.permission." + name for name in (
    "INTERNET", "USE_BIOMETRIC", "CAMERA", "ACCESS_NETWORK_STATE", "POST_NOTIFICATIONS"
)}
allowed.add("dev.ldkpocket.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION")
actual = set(re.findall(r"uses-permission[^:]*: name='([^']+)'", sys.argv[2]))
if actual != allowed:
    raise SystemExit(f"Unexpected permission change: {actual ^ allowed}")
with ZipFile(sys.argv[1]) as package:
    manifest = package.read("AndroidManifest.xml")
    gallery = any("GalleryActivity".encode(enc) in manifest for enc in ("utf-8", "utf-16le"))
    gallery_code = any(b"Ldev/ldkpocket/GalleryActivity;" in package.read(f)
                       for f in package.namelist() if f.endswith(".dex"))
    if gallery != sys.argv[1].endswith("-debug.apk") or gallery != gallery_code:
        raise SystemExit("The demo activity and its code must appear only in debug APKs")
    abis = {p.split("/")[1] for p in package.namelist() if p.startswith("lib/") and p.endswith(".so")}
    if abis != {"arm64-v8a"}:
        raise SystemExit(f"Unexpected APK architectures: {abis}")
PY
done
sha256sum "$debug" "$release" | tee target/SHA256SUMS
