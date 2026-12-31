#!/usr/bin/env bash
# Signs an APK of build-apk.sh, on Linux with a JDK from 11 on.
# Usage: sign-apk.sh <work-dir> <unsigned.apk> <signed.apk>
# KEYSTORE names the keystore to sign with, KEYSTORE_PASSWORD holds its password and KEYSTORE_ALIAS its key, fundacad
# unless set. Without KEYSTORE the key is <work-dir>/trial.keystore, made on the first run. Android takes an update only
# when the same key signed it. EXPECTED_CERT refuses a key whose certificate has another SHA-256.
set -euo pipefail

[ $# -eq 3 ] || { sed -n '2,/^set/{/^set/!s/^# \{0,1\}//p}' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
work=$(realpath "$1")
. "$here/sdk.sh"

if [ -n "${KEYSTORE:-}" ]; then
  [ -s "$KEYSTORE" ] || { echo "no keystore at $KEYSTORE" >&2; exit 1; }
  [ -n "${KEYSTORE_PASSWORD:-}" ] || { echo "KEYSTORE_PASSWORD is not set" >&2; exit 1; }
  key=$KEYSTORE alias=${KEYSTORE_ALIAS:-fundacad}
else
  key=$work/trial.keystore alias=trial KEYSTORE_PASSWORD=android
  [ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias trial \
    -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=FundaCAD trial build" 2>/dev/null
fi
export KEYSTORE_PASSWORD
rm -f "$3"
"$tools/apksigner" sign --ks "$key" --ks-key-alias "$alias" --ks-pass env:KEYSTORE_PASSWORD --min-sdk-version 29 \
  --out "$3.part" "$2"
rm -f "$3.part.idsig"
"$tools/apksigner" verify --verbose --print-certs --min-sdk-version 29 "$3.part" | tee "$work/verify.txt"
if [ -n "${EXPECTED_CERT:-}" ]; then
  grep -qix "Signer #1 certificate SHA-256 digest: $EXPECTED_CERT" "$work/verify.txt" \
    || { echo "another key signed this, installed copies would refuse it" >&2; rm -f "$3.part"; exit 1; }
fi
mv "$3.part" "$3"
echo "$3: $(stat -c %s "$3") bytes, SHA-256 $(sha256sum "$3" | cut -d' ' -f1)"
