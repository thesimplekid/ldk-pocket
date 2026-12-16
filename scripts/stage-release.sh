#!/usr/bin/env bash
# No signing, network access or publishing. Run only after external signing.
set -euo pipefail
signed=$(realpath "${1:?Expected signed release APK}")
fingerprint=${2:?Expected trusted release certificate SHA-256 in hex}
cd "$(dirname "$0")/.."
tools="$ANDROID_HOME/build-tools/36.0.0"
unsigned=target/release/ldk-pocket-arm64-unsigned.apk
dest=target/distribution
[[ $fingerprint =~ ^[[:xdigit:]]{64}$ ]]
"$tools/zipalign" -c -P 16 4 "$signed"
report=$("$tools/apksigner" verify --verbose --print-certs "$signed")
grep -q '^Verified using v[23] scheme .*: true$' <<<"$report"
grep -qx 'Number of signers: 1' <<<"$report"
grep -ix "Signer #1 certificate SHA-256 digest: $fingerprint" <<<"$report"
python3 - "$unsigned" "$signed" <<'PY'
from zipfile import ZipFile
import sys
def payload(path):
    with ZipFile(path) as archive:
        names = archive.namelist()
        if len(names) != len(set(names)):
            raise SystemExit("Duplicate APK entries")
        return {name: archive.read(name) for name in names}
if payload(sys.argv[1]) != payload(sys.argv[2]):
    raise SystemExit("Signed payload differs from unsigned build. Use v2/v3 signing without v1.")
PY
mkdir -p "$dest"
install -m644 "$signed" "$dest/ldk-pocket-arm64.apk"
install -m644 distribution/{release-notes.md,zapstore.yaml} "$dest/"
(cd "$dest"; sha256sum ldk-pocket-arm64.apk >SHA256SUMS)
