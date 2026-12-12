//! Keep the app's window inside the screen's safe area.
//!
//! winit 0.30 reports the safe area as the window's inner size on iOS, while the Metal layer covers
//! the whole window. eframe sizes the surface and egui's screen from that inner size, so a
//! full-screen window draws everything stretched (a circle comes out as an ellipse) and egui-winit
//! then subtracts the safe-area insets a second time. Framing the window to the safe area makes the
//! two sizes agree and its own insets zero. A backdrop window behind it fills the status bar and
//! home indicator strips in the theme's chrome colour.
//!
//! Only module besides `ios_picker` that calls UIKit; every call is on the main thread.

#![allow(unsafe_code)]

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_ui_kit::{UIApplication, UIColor, UICoordinateSpace, UIViewController, UIWindow, UIWindowScene};

struct Backdrop {
    window: Retained<UIWindow>,
    drawing: Retained<UIWindow>,
    color: Option<[u8; 4]>,
}

thread_local! {
    static BACKDROP: RefCell<Option<Backdrop>> = const { RefCell::new(None) };
}

fn active_scene(mtm: MainThreadMarker) -> Option<Retained<UIWindowScene>> {
    let app = UIApplication::sharedApplication(mtm);
    app.connectedScenes().into_iter().find_map(|scene| scene.downcast::<UIWindowScene>().ok())
}

/// Frame the app's window to the safe area and colour the strips around it. Call once a frame; it
/// changes nothing when the layout and colour are unchanged.
pub(super) fn fit(chrome: [u8; 4]) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(scene) = active_scene(mtm) else { return };
    BACKDROP.with_borrow_mut(|slot| {
        let Some(drawing) = slot.as_ref().map(|b| b.drawing.clone()).or_else(|| scene.keyWindow()) else { return };
        let backdrop = slot.get_or_insert_with(|| {
            let window = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), &scene);
            // UIKit rotates a controller's view with the scene. Its safe area then
            // puts a landscape phone's cutout at the side of the drawing.
            let controller = UIViewController::new(mtm);
            if let Some(view) = controller.view() {
                view.setBackgroundColor(Some(&UIColor::clearColor()));
            }
            window.setRootViewController(Some(&controller));
            window.setWindowLevel(-1.0);
            window.setUserInteractionEnabled(false);
            window.setHidden(false);
            Backdrop { window, drawing, color: None }
        });
        let full = if objc2::available!(ios = 26.0) {
            scene.effectiveGeometry().coordinateSpace(mtm).bounds()
        } else {
            // SAFETY: Before iOS 26 UIWindowScene exposes its coordinateSpace directly.
            let space: Retained<ProtocolObject<dyn UICoordinateSpace>> = unsafe { objc2::msg_send![&*scene, coordinateSpace] };
            space.bounds()
        };
        if backdrop.window.frame() != full {
            backdrop.window.setFrame(full);
        }
        if backdrop.color != Some(chrome) {
            let [r, g, b, a] = chrome.map(|c| f64::from(c) / 255.0);
            backdrop.window.setBackgroundColor(Some(&UIColor::colorWithRed_green_blue_alpha(r, g, b, a)));
            backdrop.color = Some(chrome);
        }
        let Some(view) = backdrop.window.rootViewController().and_then(|c| c.viewIfLoaded()) else { return };
        view.layoutIfNeeded();
        let mut inset = view.safeAreaInsets();
        let display = scene.screen().bounds();
        if full.size.width + 1.0 < display.size.width || full.size.height + 1.0 < display.size.height {
            // A resized iPad window overlays its window controls on the upper left.
            inset.top += 40.0;
        }
        let safe = CGRect::new(
            CGPoint::new(full.origin.x + inset.left, full.origin.y + inset.top),
            CGSize::new(full.size.width - inset.left - inset.right, full.size.height - inset.top - inset.bottom),
        );
        if backdrop.drawing.frame() != safe {
            backdrop.drawing.setFrame(safe);
        }
    });
}

/// The part of the drawing window covered by a docked software keyboard, in UIKit points.
/// The system layout guide tracks the keyboard animation and ignores a floating iPad keyboard.
pub(super) fn keyboard_overlap() -> f32 {
    let Some(mtm) = MainThreadMarker::new() else { return 0.0 };
    let Some(view) = active_scene(mtm).and_then(|s| s.keyWindow()).and_then(|w| w.rootViewController()).and_then(|c| c.viewIfLoaded()) else {
        return 0.0;
    };
    let keyboard = view.keyboardLayoutGuide();
    // With a hardware or hidden keyboard the guide must collapse to the view bottom.
    // Its default bottom safe area is already excluded by fit().
    if keyboard.usesBottomSafeArea() {
        keyboard.setUsesBottomSafeArea(false);
    }
    let guide = keyboard.layoutFrame();
    let bounds = view.bounds();
    if guide.size.height <= 0.0 {
        return 0.0;
    }
    (bounds.origin.y + bounds.size.height - guide.origin.y).clamp(0.0, guide.size.height) as f32
}
