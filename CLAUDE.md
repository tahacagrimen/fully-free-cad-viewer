# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

`AGENTS.md` (imported above) holds the CADCraft rules, the crate layers, the command system and the checks. This file adds what is specific to this fork.

## What this fork is

**CAD Free View** is a free iOS viewer for DWG/DXF built on CADCraft. It has no ads, in-app purchases, accounts or backend. The roadmap is issue #1 on `tahacagrimen/fully-free-cad-viewer`.

- The app name and user-visible feature names must not use "DWG", "FastView", "AutoCAD" or the ArtCraft brand.
- Clean room: never copy another viewer's code, assets or wording.
- Keep the fork additive so `upstream` (storytold/cadcraft) still merges: iOS-only work goes in `apps/cadview-ios` and `crates/ui-touch`. Changes to shared crates stay small, such as visibility flags or a public helper.

## Git workflow (maintainer's choice, overrides the branch and PR steps in AGENTS.md)

- Work on `main`. Don't create feature branches.
- Commit and push straight to `origin/main`; no pull requests for our own changes.
- `upstream` is storytold/cadcraft. Never push there and never open pull requests there unless asked.
- Commits use the GitHub noreply email set in the local git config. Don't change it.

## Commands

If `cargo` is missing from `PATH`, prepend `/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin` (rustup from Homebrew). Targets in use: `aarch64-apple-ios-sim` and `aarch64-apple-ios`.

```sh
apps/cadview-ios/scripts/bundle.sh                 # release build → target/ios/sim/CADView.app (ad hoc signed, sample.dxf bundled)
apps/cadview-ios/scripts/bundle.sh --run <UDID>    # also install and launch in that simulator
apps/cadview-ios/scripts/bundle.sh --device        # device build; needs CODESIGN_IDENTITY and PROVISIONING_PROFILE
apps/cadview-ios/scripts/bundle.sh --archive       # device build in target/ios/CADView.xcarchive, for xcodebuild -exportArchive
cargo test -p cadcraft-ui-touch                    # touch UI tests (host)
cargo test -p cadcraft-ui-touch a_held_finger      # one test, by name filter
cargo clippy -p cadcraft-ui-touch --all-targets -- -D warnings
cargo clippy -p cadview-ios --target aarch64-apple-ios-sim --all-targets -- -D warnings   # the app only lints for an iOS target
cargo xtask layers                                 # ui-touch is L5; cadview-ios is exempt like the other apps
```

The bundle id defaults to `dev.local.cadview`. TestFlight builds use `BUNDLE_ID=com.tahacagrimen.cadfreeview`; the build number is the commit count, so commit before archiving. The App Store version is `VERSION` in `bundle.sh` (not the one in `Cargo.toml`, which is CADCraft's); raise it for each release. `bundle.sh` fills in `ios/Info.plist`, and also compiles `ios/AppIcon.png` with `actool` when that file exists.

Known failure from upstream, not ours: `cargo test -p cadcraft-ui-egui` fails `opening::tests::the_escape_that_closes_a_list_grips_choices_does_not_cancel_the_open`.

## iOS architecture

**Host (`apps/cadview-ios/src/main.rs`, `Shell`):**
- It wraps a full `CadApp` (an empty `Session`) plus a `TouchUi`.
- `raw_input_hook` order matters. It first sets `safe_area_insets` (with the keyboard) and the system theme from `platform`, then lets `TouchUi` rewrite the gestures, and only then hands the input to the `CadApp` hooks.
- `TouchUi::show` returns `Action`s that only the host can carry out: for example `PickFiles` (the system picker), `PickPhoto` (the photo library), `Tick` (a haptic tap) and `SavePreferences`.
- DWG is converted in-process (`dwg_worker::allow_in_process`), because iOS has no child processes. A file that makes the third-party reader abort ends the whole app.

**Platform modules (`src/platform/`):**
- These are the only places `unsafe` is allowed: `ios_picker.rs` (UIDocumentPicker), `ios_scene.rs` and `ios_window.rs`.
- iOS 27 ends an app built with its SDK at launch unless it adopts scenes, and winit 0.30 makes its window without one. `Info.plist` names the scene delegate in `ios_scene.rs`, and `ios_window` puts winit's window in the scene. Files from other apps arrive at the scene delegate, not at an application delegate.
- The app draws on the whole screen. winit 0.30 reports the safe area as `inner_size()` while the layer covers the full window, so `ios_window::cover_the_screen` gives winit's window class zero `safeAreaInsets` before the first frame. The real insets and the system's appearance come from a clear probe window behind it and reach egui through `raw_input_hook`.
- `ios_window::fit` runs once a frame. It also sets the window's light or dark style from `TouchUi::top_color`, so the status bar stays readable on the drawing. Call `ios_window::dress` on every controller the app presents, so it follows the app's theme instead.
- Drawings live in `Documents` (the Files app shows that folder). Shared files arrive through `Documents/Inbox`.

**Preferences:**
- eframe has no storage folder on iOS, so `persistence_path` points to `Library/Application Support/settings.ron`.
- An idle app runs no frames, so eframe's periodic autosave never fires. A preference change must emit `Action::SavePreferences`, which writes and flushes the file at once.

**Touch UI (`crates/ui-touch`):**
- `TouchUi::prepare` hides all of the desktop chrome through `UiState` flags: menus, toolbars, palettes, status bar, command line, viewcube, viewport label and toolsets strip.
- `draw` gives the CAD canvas the whole screen (`app.guarded_ui`) and draws everything else over it: the floating top row, the tab bar or the open tool's card, the corner buttons and the sheets. `fit_between` fits the drawing into the part none of them covers; `zoom extents` alone would put it under the bars.
- Build new UI from these modules, not from raw egui widgets:
  - `theme.rs`: `Palette` (light and dark colours), text sizes and weights.
  - `widgets.rs`: rows, groups, buttons, pills, switches, fields and `bottom_card` (stands at the right on a phone held sideways).
  - `sheet.rs`: the bottom `Sheet` (a side panel on wide screens) and `alert`. A closing sheet lets touches through.
  - `glyphs.rs`: the icons, our own path strings. Don't use SF Symbols.
- Screens: `files.rs` (home) with `files/manage.rs` (one file's actions) and `preview.rs` (thumbnails, cached in `Library/Caches/previews`), `settings.rs`, `sheets.rs` (layers, views, more), `save.rs`, `search.rs`, `measure.rs`, `drafting.rs` (markup and edit), `media.rs`, `model.rs` (controls over the 3D viewer).
- After a state change outside egui's own widgets, call `ctx.request_repaint()`: an idle app draws no frame, and the next tap would meet the old screen.
- All actions go through `app.run(id, json)`. The measure tool uses `dist`, `area` and `id`; search uses `find`, `zoom {mode:"object"}` and `select`; the settings use `options {modelBackground}` and the More sheet `grid`.
- `gestures.rs` rewrites the input:
  - A primary press on the canvas becomes a middle-button drag, which pans.
  - A press that stays put becomes a tap; a second finger cancels it.
  - Holding 0.35 s while the measure tool is on switches to aiming: pointer moves are swallowed, the aim point sits above the finger, and lifting the finger picks it.
  - Rects that other controls draw over the canvas (`set_over_canvas`) keep their touches as clicks.
- The canvas is drawn by a GPU paint callback, not into a texture. A second view of the drawing, such as the measure magnifier, uses `cadcraft_ui_egui::canvas::paint_view`, which redraws the display list on the CPU.
- `gpu::set_dense_screen` makes hairlines two device pixels wide and curves smooth for the phone's pixels. It is off on the desktop.

## Testing on the simulator

- Verify UI changes in the iOS Simulator: build with `bundle.sh`, install with `xcrun simctl install`, launch with `simctl launch`.
- Taps sent right after opening a drawing can land while it is still loading and get lost. Wait about 2 s before the next tap.
- Before a TestFlight upload, launch the build in a simulator whose iOS is as new as the SDK: UIKit enforces some rules only there. The iPhone 17 Pro with iOS 26 let a build through that crashed on every iOS 27 phone.
- Check light and dark, and turn the phone both ways: the drawing must be fitted again each time.
- Never wrap `simctl launch --console-pty` in `timeout`: it kills the app, which looks like a crash.
- The simulator tool's `text` action refuses to paste. Type by tapping the on-screen keyboard keys.
