# iOS feasibility spike (Phase 0) — results, 2026-12-12

Run on the iOS 26.4 simulator (iPhone 17 Pro), Xcode 27.2, Rust 1.100.1.

| Spike | Result |
|---|---|
| A: engine, io (with craft-dwg/acadrust), render and ui-egui build for `aarch64-apple-ios-sim` | Pass, no source changes |
| B: eframe + wgpu (Metal) window on iOS | Pass after one fix: wgpu's default limits ask for 16 inter-stage shader variables, the simulator's Metal device has 15, so the device is now created with `adapter.limits()` |
| C: a DWG bundled in the app opens in-process | Pass: `examples/apartment.dxf` converted to DWG 2004 (AC1018) opens and draws on the GPU canvas (walls, hatches, door arcs, MTEXT, dimensions); object properties are correct |
| Touch | Pinch zooms (too aggressively for a finger); desktop close buttons are too small to hit reliably |

## Findings that shape Phase 1+

- The desktop UI runs as is but is unusable on a phone: palettes cover the canvas, the menu bar sits under the status bar and the Dynamic Island (no safe-area handling), touch targets are desktop-sized. A touch-first UI (`crates/ui-touch`) is required, as planned.
- DWG runs in-process (`allow_in_process`), because iOS has no child processes. A file that makes the third-party reader abort ends the app (desktop only loses a worker). Mitigation to plan: size/limit checks before decoding and a crash-recovery note on next launch.
- Not yet checked: a real device (needs signing), large DWGs and memory, accesskit/VoiceOver on iOS, the system file picker (UIDocumentPicker; no `rfd` on iOS).

## How to rebuild the spike

```sh
cargo build --release --target aarch64-apple-ios-sim -p cadview-ios
```

Bundle the binary with an `Info.plist` (bundle id `dev.local.cadview`, executable `cadview-ios`) and an optional `sample.dwg` into `CADView.app`, sign ad hoc (`codesign -s - --force CADView.app`) and install with `xcrun simctl install <udid> CADView.app`. Phase 1 replaces this with an Xcode project.
