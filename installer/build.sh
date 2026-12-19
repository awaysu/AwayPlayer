#!/bin/sh
# Build the release files (Git Bash):  sh installer/build.sh
#   -> target/dist/AwayPlayer-Setup-v<version>.exe and AwayPlayer-v<version>-portable.zip
# Signed when a certificate "CN=Awaysu" is in the current user's certificate store.
set -e
cd "$(dirname "$0")/.."
export MSYS_NO_PATHCONV=1
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
STAGE=target/stage
DIST=target/dist
SETUP="$DIST/AwayPlayer-Setup-v$VERSION.exe"
ISCC="$LOCALAPPDATA/Programs/Inno Setup 6/ISCC.exe"
[ -f "$ISCC" ] || ISCC="/c/Program Files (x86)/Inno Setup 6/ISCC.exe"

THUMB=$(powershell -NoProfile -Command "(Get-ChildItem Cert:\CurrentUser\My | Where-Object { \$_.Subject -like 'CN=Awaysu,*' -and \$_.HasPrivateKey -and \$_.NotAfter -gt (Get-Date) } | Sort-Object NotAfter -Descending | Select-Object -First 1).Thumbprint" | tr -d '\r\n ')
SIGNTOOL=$(ls "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64/signtool.exe 2>/dev/null | tail -1)
sign() {
    if [ -n "$THUMB" ] && [ -n "$SIGNTOOL" ]; then
        "$SIGNTOOL" sign /q /sha1 "$THUMB" /fd sha256 /tr http://timestamp.digicert.com /td sha256 "$1"
    else
        echo "no certificate or signtool: $1 is not signed"
    fi
}

cargo build --release
rm -rf "$STAGE" && mkdir -p "$STAGE" "$DIST"
cp target/release/AwayVideoPlayer.exe lib/libmpv-2.dll LICENSE LICENSE-GPL-3.0.txt README.md THIRD-PARTY.md "$STAGE/"
sign "$STAGE/AwayVideoPlayer.exe"
"$ISCC" /Q "/DMyAppVersion=$VERSION" "/DSourceDir=$(cygpath -wa "$STAGE")" "/DOutputDir=$(cygpath -wa "$DIST")" installer/AwayPlayer.iss
sign "$SETUP"
python -c "
import sys, zipfile, os
with zipfile.ZipFile(sys.argv[2], 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for n in sorted(os.listdir(sys.argv[1])): z.write(os.path.join(sys.argv[1], n), n)
" "$STAGE" "$DIST/AwayPlayer-v$VERSION-portable.zip"
ls -la "$DIST"
