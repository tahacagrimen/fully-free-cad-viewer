# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

`AGENTS.md` (imported above) holds the CADCraft rules, the crate layers, the command system and the checks. This file adds what is specific to this fork.

## What this fork is

**CAD View** (working name; the final name is not decided) is a free iOS viewer for DWG/DXF built on CADCraft. It has no ads, in-app purchases, accounts or backend. The roadmap is issue #1 on `tahacagrimen/fully-free-cad-viewer`.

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
cargo test -p cadcraft-ui-touch                    # touch UI tests (host)
cargo test -p cadcraft-ui-touch a_held_finger      # one test, by name filter
cargo clippy -p cadcraft-ui-touch --all-targets -- -D warnings
cargo clippy -p cadview-ios --target aarch64-apple-ios-sim --all-targets -- -D warnings   # the app only lints for an iOS target
cargo xtask layers                                 # ui-touch is L5; cadview-ios is exempt like the other apps
```

The bundle id defaults to `dev.local.cadview`. `bundle.sh` fills in `ios/Info.plist`, and also compiles `ios/AppIcon.png` with `actool` when that file exists.

Known failure from upstream, not ours: `cargo test -p cadcraft-ui-egui` fails `opening::tests::the_escape_that_closes_a_list_grips_choices_does_not_cancel_the_open`.

## iOS architecture

**Host (`apps/cadview-ios/src/main.rs`, `Shell`):**
- It wraps a full `CadApp` (an empty `Session`) plus a `TouchUi`.
- `raw_input_hook` order matters. It first zeroes `safe_area_insets`, then lets `TouchUi` rewrite the gestures, and only then hands the input to the `CadApp` hooks.
- `TouchUi::show` returns `Action`s that only the host can carry out: `PickFiles` (the system picker) and `SavePreferences`.
- DWG is converted in-process (`dwg_worker::allow_in_process`), because iOS has no child processes. A file that makes the third-party reader abort ends the whole app.

**Platform modules (`src/platform/`):**
- These are the only places `unsafe` is allowed: `ios_picker.rs` (UIDocumentPicker) and `ios_window.rs`.
- `ios_window::fit` works around a winit 0.30 iOS bug: `inner_size()` reports the safe area while the layer covers the full screen. The fix frames every scene window to the safe area and puts a backdrop window in the chrome colour behind it, so egui must not add the insets a second time.
- Drawings live in `Documents` (the Files app shows that folder). Shared files arrive through `Documents/Inbox`.

**Preferences:**
- eframe has no storage folder on iOS, so `persistence_path` points to `Library/Application Support/settings.ron`.
- An idle app runs no frames, so eframe's periodic autosave never fires. A preference change must emit `Action::SavePreferences`, which writes and flushes the file at once.

**Touch UI (`crates/ui-touch`):**
- `TouchUi::prepare` hides all of the desktop chrome through `UiState` flags: menus, toolbars, palettes, status bar, command line, viewcube, viewport label and toolsets strip.
- `draw` lays out the top bar and the toolbar, then lets `app.guarded_ui` draw the CAD canvas in the space between. Tools (`measure.rs`, `search.rs`) and bottom sheets (`sheets.rs`) are drawn on top of it.
- All actions go through `app.run(id, json)`. The measure tool uses `dist`, `area` and `id`; search uses `find`, `zoom {mode:"object"}` and `select`; the More sheet uses `options {modelBackground}` and `grid`.
- `gestures.rs` rewrites the input:
  - A primary press on the canvas becomes a middle-button drag, which pans.
  - A press that stays put becomes a tap; a second finger cancels it.
  - Holding 0.35 s while the measure tool is on switches to aiming: pointer moves are swallowed, the aim point sits above the finger, and lifting the finger picks it.
  - Rects that other controls draw over the canvas (`set_over_canvas`) keep their touches as clicks.
- The canvas is drawn by a GPU paint callback, not into a texture. A second view of the drawing, such as the measure magnifier, uses `cadcraft_ui_egui::canvas::paint_view`, which redraws the display list on the CPU.

## Testing on the simulator

- Verify UI changes in the iOS Simulator: build with `bundle.sh`, install with `xcrun simctl install`, launch with `simctl launch`.
- Taps sent right after opening a drawing can land while it is still loading and get lost. Wait about 2 s before the next tap.
- Never wrap `simctl launch --console-pty` in `timeout`: it kills the app, which looks like a crash.
- The simulator tool's `text` action refuses to paste. Type by tapping the on-screen keyboard keys.
