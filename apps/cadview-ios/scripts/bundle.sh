#!/bin/zsh
# Build CAD Free View for iOS and assemble the .app bundle (no Xcode project: cargo builds the
# executable, which owns main(); this script adds Info.plist, the icon catalog and the sample
# drawing, then signs).
#
#   apps/cadview-ios/scripts/bundle.sh                 simulator build (target/ios/sim/CADView.app)
#   apps/cadview-ios/scripts/bundle.sh --run UDID      ... then install and launch on that simulator
#   apps/cadview-ios/scripts/bundle.sh --device        device build; needs CODESIGN_IDENTITY and
#                                                      PROVISIONING_PROFILE (path to .mobileprovision)
#
# Environment: BUNDLE_ID (default dev.local.cadview), PROFILE=debug for a debug build.
set -euo pipefail

here=${0:A:h}
app_dir=${here:h}
root=${app_dir:h:h}
cd "$root"

mode=sim
run_udid=""
while (( $# )); do
  case $1 in
    --device) mode=device ;;
    --run) run_udid=$2; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

target=aarch64-apple-ios-sim
[[ $mode == device ]] && target=aarch64-apple-ios
profile=${PROFILE:-release}
cargo_flags=(--target "$target" -p cadview-ios)
[[ $profile == release ]] && cargo_flags+=(--release)

cargo build "${cargo_flags[@]}"

bundle_id=${BUNDLE_ID:-dev.local.cadview}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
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

if [[ $mode == device ]]; then
  : "${CODESIGN_IDENTITY:?set CODESIGN_IDENTITY to your Apple Development signing identity}"
  : "${PROVISIONING_PROFILE:?set PROVISIONING_PROFILE to the .mobileprovision for $bundle_id}"
  cp "$PROVISIONING_PROFILE" "$app/embedded.mobileprovision"
  ents=$(mktemp)
  security cms -D -i "$PROVISIONING_PROFILE" > "$ents.full"
  /usr/libexec/PlistBuddy -x -c "Print :Entitlements" "$ents.full" > "$ents"
  codesign --force --sign "$CODESIGN_IDENTITY" --entitlements "$ents" "$app"
  rm -f "$ents" "$ents.full"
else
  codesign --force --sign - "$app" >/dev/null 2>&1
fi
echo "built $app"

if [[ -n $run_udid ]]; then
  xcrun simctl install "$run_udid" "$app"
  xcrun simctl launch "$run_udid" "$bundle_id"
fi
