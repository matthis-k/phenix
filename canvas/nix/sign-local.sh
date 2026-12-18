# Included by the Nix writeShellApplication wrapper.
# This is a local development key, NOT a release signing credential.
# Usage: phenix-canvas-sign INPUT.apk [OUTPUT.apk]
#        phenix-canvas-sign --install INPUT.apk
umask 077
key_dir="${XDG_DATA_HOME:-$HOME/.local/share}/phenix-canvas/signing"
mkdir -p "$key_dir"
key="$key_dir/debug.p12"
if [ ! -f "$key" ]; then
    keytool -genkeypair -storetype PKCS12 -keystore "$key" \
      -storepass android -keypass android -alias androiddebugkey \
      -keyalg RSA -keysize 2048 -validity 10000 \
      -dname "CN=Phenix Canvas Local Development" -noprompt
fi
if [ "${1:-}" = "--install" ]; then
    input="${2:?Input APK required}"
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    output="$tmp/phenix-canvas.apk"
else
    input="${1:?Input APK required}"
    output="${2:-${input%.apk}-signed.apk}"
fi
"$APKSIGNER" sign --ks "$key" --ks-key-alias androiddebugkey \
    --ks-pass pass:android --key-pass pass:android \
    --out "$output" "$input"
"$APKSIGNER" verify --verbose "$output"
if [ "${1:-}" = "--install" ]; then
    adb install -r "$output"
else
    printf 'Signed APK: %s\n' "$output"
fi
