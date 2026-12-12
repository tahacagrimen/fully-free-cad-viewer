#!/bin/zsh
# Build CAD Free View for iOS and assemble the .app bundle (no Xcode project: cargo builds the
# executable, which owns main(); this script adds Info.plist, the icon catalog and the sample
# drawing, then signs).
#
#   apps/cadview-ios/scripts/bundle.sh                 simulator build (target/ios/sim/CADView.app)
#   apps/cadview-ios/scripts/bundle.sh --run UDID      ... then install and launch on that simulator
#   apps/cadview-ios/scripts/bundle.sh --device        device build; needs CODESIGN_IDENTITY and
#                                                      PROVISIONING_PROFILE (path to .mobileprovision)
#   apps/cadview-ios/scripts/bundle.sh --archive       device build, then target/ios/CADView.xcarchive
#                                                      for `xcodebuild -exportArchive` (TestFlight)
#
# Environment: BUNDLE_ID (default dev.local.cadview), VERSION (default below), PROFILE=debug for a debug build.
set -euo pipefail

here=${0:A:h}
app_dir=${here:h}
root=${app_dir:h:h}
cd "$root"

mode=sim
archive=""
run_udid=""
while (( $# )); do
  case $1 in
    --device) mode=device ;;
    --archive) mode=device; archive=target/ios/CADView.xcarchive ;;
    --run) run_udid=$2; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

target=aarch64-apple-ios-sim
[[ $mode == device ]] && target=aarch64-apple-ios
export IPHONEOS_DEPLOYMENT_TARGET=17.0
profile=${PROFILE:-release}
cargo_flags=(--target "$target" -p cadview-ios)
[[ $profile == release ]] && cargo_flags+=(--release)

cargo build "${cargo_flags[@]}"

bundle_id=${BUNDLE_ID:-dev.local.cadview}
version=${VERSION:-1.0} # the app's own version in the App Store; the one in Cargo.toml is CADCraft's
build=$(git rev-list --count HEAD 2>/dev/null || echo 1)

out=target/ios/$mode
app=$out/CADView.app
rm -rf "$app"
mkdir -p "$app"
cp "target/$target/$profile/cadview-ios" "$app/cadview-ios"
sed -e "s/\$(BUNDLE_ID)/$bundle_id/" -e "s/\$(VERSION)/$version/" -e "s/\$(BUILD)/$build/" \
  "$app_dir/ios/Info.plist" > "$app/Info.plist"
cp "$app_dir/ios/PrivacyInfo.xcprivacy" "$app/PrivacyInfo.xcprivacy"
cp -R "$app_dir"/ios/*.lproj "$app/"
cp examples/apartment.dxf "$app/sample.dxf"

# App icon: compile an asset catalog from the 1024-pixel master with actool, which also writes the
# icon keys into a partial Info.plist that is merged into the bundle's.
icon=$app_dir/ios/AppIcon.png
work=$(mktemp -d)
set=$work/Assets.xcassets/AppIcon.appiconset
mkdir -p "$set"
cp "$icon" "$set/AppIcon.png"
cat > "$set/Contents.json" <<'JSON'
{ "images": [ { "filename": "AppIcon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024" } ],
"info": { "author": "xcode", "version": 1 } }
JSON
platform=iphonesimulator
[[ $mode == device ]] && platform=iphoneos
xcrun actool "$work/Assets.xcassets" --compile "$app" --platform "$platform" \
  --minimum-deployment-target 17.0 --target-device iphone --target-device ipad \
  --app-icon AppIcon --output-partial-info-plist "$work/icon.plist" >/dev/null
/usr/libexec/PlistBuddy -c "Merge $work/icon.plist" "$app/Info.plist" >/dev/null
rm -rf "$work"

# What Xcode writes about the build tools; the App Store refuses an app without it.
if [[ $mode == device ]]; then
  sdk() { xcrun --sdk iphoneos "$@"; }
  xcode=$(xcodebuild -version | awk 'NR==1 { split($2, v, "."); printf "%02d%d%d", v[1], v[2], v[3] }')
  for entry in \
    "DTPlatformName iphoneos" "DTPlatformVersion $(sdk --show-sdk-version)" \
    "DTPlatformBuild $(sdk --show-sdk-build-version)" "DTSDKName iphoneos$(sdk --show-sdk-version)" \
    "DTSDKBuild $(sdk --show-sdk-build-version)" "DTXcode $xcode" \
    "DTXcodeBuild $(xcodebuild -version | awk 'NR==2 { print $3 }')" \
    "DTCompiler com.apple.compilers.llvm.clang.1_0" "BuildMachineOSBuild $(sw_vers -buildVersion)"; do
    /usr/libexec/PlistBuddy -c "Add :${entry%% *} string ${entry#* }" "$app/Info.plist"
  done
  /usr/libexec/PlistBuddy -c "Add :CFBundleSupportedPlatforms array" \
    -c "Add :CFBundleSupportedPlatforms:0 string iPhoneOS" \
    -c "Add :UIRequiredDeviceCapabilities array" -c "Add :UIRequiredDeviceCapabilities:0 string arm64" "$app/Info.plist"
fi

if [[ $mode == device ]]; then
  : "${CODESIGN_IDENTITY:?set CODESIGN_IDENTITY to your Apple Development signing identity}"
  : "${PROVISIONING_PROFILE:?set PROVISIONING_PROFILE to the .mobileprovision for $bundle_id}"
  cp "$PROVISIONING_PROFILE" "$app/embedded.mobileprovision"
  ents=$(mktemp)
  security cms -D -i "$PROVISIONING_PROFILE" > "$ents.full"
  /usr/libexec/PlistBuddy -x -c "Print :Entitlements" "$ents.full" > "$ents"
  # A wildcard profile grants "TEAM.*"; the app has to be signed with its own identifier.
  team=$(/usr/libexec/PlistBuddy -c "Print :TeamIdentifier:0" "$ents.full")
  /usr/libexec/PlistBuddy -c "Set :application-identifier $team.$bundle_id" "$ents"
  /usr/libexec/PlistBuddy -c "Delete :keychain-access-groups" "$ents" 2>/dev/null || true
  codesign --force --sign "$CODESIGN_IDENTITY" --entitlements "$ents" "$app"
  rm -f "$ents" "$ents.full"
else
  codesign --force --sign - "$app" >/dev/null 2>&1
fi
echo "built $app"

if [[ -n $archive ]]; then
  rm -rf "$archive"
  mkdir -p "$archive/Products/Applications"
  cp -R "$app" "$archive/Products/Applications/"
  cat > "$archive/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>ApplicationProperties</key><dict>
<key>ApplicationPath</key><string>Applications/CADView.app</string>
<key>Architectures</key><array><string>arm64</string></array>
<key>CFBundleIdentifier</key><string>$bundle_id</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$build</string>
<key>SigningIdentity</key><string>$CODESIGN_IDENTITY</string>
</dict>
<key>ArchiveVersion</key><integer>2</integer>
<key>CreationDate</key><date>$(date -u +%Y-%m-%dT%H:%M:%SZ)</date>
<key>Name</key><string>CAD Free View</string>
<key>SchemeName</key><string>CADView</string>
</dict></plist>
PLIST
  plutil -lint "$archive/Info.plist" >/dev/null
  echo "archived $archive"
fi

if [[ -n $run_udid ]]; then
  xcrun simctl install "$run_udid" "$app"
  xcrun simctl launch "$run_udid" "$bundle_id"
fi
