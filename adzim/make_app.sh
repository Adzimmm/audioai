#!/bin/zsh
# Build AudioAI.app (SoundCraft, the AdzimKraf fork) and install it, so it shows in Spotlight and Launchpad.
#   adzim/make_app.sh [--skip-build] [--dest /Applications] [--arch arm64|universal] [--stage DIR]
# --stage only leaves the finished app in DIR, for other Macs (adzim/installer/build-mac.sh): nothing is installed here.
# Signed ad hoc, for this Mac only, unless MACOS_SIGN_IDENTITY is set. Low parallelism, for an 8 GB Mac.
set -e
ROOT=${0:A:h:h}
SKIP=build; DEST=/Applications; ARCH=""; STAGE=""
while (( $# )); do
  case $1 in --skip-build) SKIP=skip;; --dest) DEST=$2; shift;; --arch) ARCH=$2; shift;; --stage) STAGE=$2; shift;; *) echo "unknown argument: $1"; exit 2;; esac; shift
done
cd "$ROOT"
. "$ROOT/adzim/installer/mac-common.sh"
mac_check_brain kraf_otak.py
mac_build_flags "$ROOT"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
mac_build "$ARCH" "-p soundcraft -p soundcraft-cli" soundcraft soundcraft-cli $SKIP
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
SHA=$(git rev-parse HEAD)
WORK=$ROOT/target/suarakraf-app; APP=$WORK/AudioAI.app
rm -rf "$WORK"; mkdir -p $APP/Contents/{MacOS,Resources/adzim}

# the launcher (opens the control channel for Adzim) is the bundle's executable; it execs the engine
cp "$MAC_BIN"/soundcraft $APP/Contents/MacOS/suarakraf-engine
cp adzim/app-launcher.zsh $APP/Contents/MacOS/AudioAI
chmod 755 $APP/Contents/MacOS/AudioAI
mac_copy_brain "$APP/Contents/Resources/adzim"   # shared by all the apps (adzim-agent, beside this repo)
cp adzim/SUARAKRAF.md "$APP/Contents/Resources/adzim/"
cp "$MAC_BIN"/soundcraft-cli $APP/Contents/MacOS/soundcraft-cli
cp adzim/brand/AudioAI.icns $APP/Contents/Resources/AudioAI.icns
cp NOTICE LICENSE-MIT LICENSE-APACHE $APP/Contents/Resources/
cat > $APP/Contents/Resources/adzim-build.json <<JSON
{"version": "$VERSION", "commit": "$SHA", "branch": "$(git rev-parse --abbrev-ref HEAD)", "repo": "$(mac_repo_field "$ROOT" "$STAGE")", "built": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"}
JSON
# the same for the panel and the brain, with the app's name, port and engine
cat > $APP/Contents/Resources/adzim/build.json <<JSON
{"version": "$VERSION", "commit": "$SHA", "branch": "$(git rev-parse --abbrev-ref HEAD)", "repo": "$(mac_repo_field "$ROOT" "$STAGE")", "built": "$(date -u +%Y-%m-%dT%H:%M:%SZ)", "app_name": "AudioAI", "port": 7995, "engine": "suarakraf-engine"}
JSON

# SoundCraft's Info.plist, as SuaraKraf. Its document types are imported rather than exported, so SoundCraft.app
# keeps owning them if it is installed too.
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/${VERSION%%-*}/g" -e "s/@BUILD_SHA@/$SHA/g" \
    -e 's|<string>ai.storyteller.soundcraft</string>|<string>my.adzim.suarakraf</string>|' \
    -e 's|<string>SoundCraft</string>|<string>AudioAI</string>|g' \
    -e 's|SoundCraft records|AudioAI records|' \
    -e 's|Copyright © the SoundCraft authors.|AudioAI (AdzimKraf), built on SoundCraft © the SoundCraft authors.|' \
    -e 's|UTExportedTypeDeclarations|UTImportedTypeDeclarations|' \
    packaging/macos/Info.plist.in > $APP/Contents/Info.plist
plutil -lint $APP/Contents/Info.plist >/dev/null
printf 'APPL????' > $APP/Contents/PkgInfo
xattr -cr $APP
mac_sign $APP/Contents/MacOS/soundcraft-cli
mac_build_menubar $APP/Contents/MacOS "$ARCH"
mac_sign $APP/Contents/MacOS/agent-menubar
mac_sign --entitlements packaging/macos/entitlements.plist $APP/Contents/MacOS/suarakraf-engine
mac_sign --entitlements packaging/macos/entitlements.plist $APP
codesign --verify --strict $APP
if [[ -n $STAGE ]]; then
  mkdir -p "$STAGE"; rm -rf "$STAGE/AudioAI.app"; ditto "$APP" "$STAGE/AudioAI.app"
  echo "Made $STAGE/AudioAI.app ($VERSION)"; exit 0
fi

[[ -d "$DEST/AudioAI.app" ]] && rm -rf "$DEST/AudioAI.app"
ditto $APP "$DEST/AudioAI.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/AudioAI.app"
echo "Installed $DEST/AudioAI.app ($VERSION, ${SHA:0:7})"
# the app was renamed from SuaraKraf: the old one goes to the Trash (its settings and chats stay, in the same data folder)
if [[ -d "$DEST/SuaraKraf.app" ]] && pgrep -f "$DEST/SuaraKraf.app/" >/dev/null; then
  echo "The old $DEST/SuaraKraf.app is still open: close it, then move it to the Trash"
elif [[ -d "$DEST/SuaraKraf.app" ]]; then
  osascript -e "tell application \"Finder\" to delete POSIX file \"$DEST/SuaraKraf.app\"" >/dev/null 2>&1 || mv "$DEST/SuaraKraf.app" ~/.Trash/
  echo "Moved the old $DEST/SuaraKraf.app (old name) to the Trash"
fi
