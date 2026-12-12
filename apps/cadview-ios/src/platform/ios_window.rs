//! The app's window from edge to edge, what the system covers of it, and its appearance.
//!
//! winit 0.30 reports the safe area as the window's inner size on iOS, while the Metal layer covers
//! the whole window. eframe sizes the surface and egui's screen from that inner size, so it would
//! draw everything stretched (a circle comes out as an ellipse). [`cover_the_screen`] gives winit's
//! window class zero safe-area insets, which makes the two sizes agree on the whole window. The
//! real insets come from a clear window behind it, and the app passes them to egui.
//!
//! winit also makes its window without a scene, so [`cover_the_screen`] and [`enter`] put it in
//! one. Every call is on the main thread.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use eframe::wgpu::rwh::{HasWindowHandle, RawWindowHandle};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_ui_kit::{
    UIApplication, UICoordinateSpace, UIEdgeInsets, UIScene, UITraitEnvironment, UIUserInterfaceStyle, UIView, UIViewController, UIWindow,
    UIWindowScene,
};

struct Windows {
    /// Clear, behind the app: UIKit keeps its safe area up to date.
    probe: Retained<UIWindow>,
    drawing: Retained<UIWindow>,
}

/// What the system covers of the window (left, top, right, bottom, in points) and whether its
/// appearance is dark.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Screen {
    pub insets: [f32; 4],
    pub dark: bool,
}

thread_local! {
    static WINDOWS: RefCell<Option<Windows>> = const { RefCell::new(None) };
    static SCREEN: Cell<Option<Screen>> = const { Cell::new(None) };
    /// The appearance of the app's own screens, for the controllers it presents.
    static APP_STYLE: Cell<UIUserInterfaceStyle> = const { Cell::new(UIUserInterfaceStyle::Unspecified) };
}

fn active_scene(mtm: MainThreadMarker) -> Option<Retained<UIWindowScene>> {
    let app = UIApplication::sharedApplication(mtm);
    app.connectedScenes().into_iter().find_map(|scene| scene.downcast::<UIWindowScene>().ok())
}

extern "C-unwind" fn no_insets(_window: *mut AnyObject, _selector: Sel) -> UIEdgeInsets {
    UIEdgeInsets { top: 0.0, left: 0.0, bottom: 0.0, right: 0.0 }
}

/// winit's window. Its view is only in it once it was shown, so it may have to be found from the
/// view's controller.
fn winit_window(handle: &impl HasWindowHandle) -> Option<Retained<UIWindow>> {
    let RawWindowHandle::UiKit(handle) = handle.window_handle().ok()?.as_raw() else { return None };
    let view: NonNull<UIView> = handle.ui_view.cast();
    // SAFETY: winit's handle holds its UIView, which lives as long as the window; this is the main
    // thread, as the caller checked.
    unsafe { view.as_ref() }.window()
}

/// Show the app's windows in `scene`, which the system just connected.
pub(super) fn enter(scene: &UIScene) {
    let Some(scene) = scene.downcast_ref::<UIWindowScene>() else { return };
    WINDOWS.with_borrow(|slot| {
        if let Some(windows) = slot {
            windows.probe.setWindowScene(Some(scene));
            windows.drawing.setWindowScene(Some(scene));
            windows.drawing.makeKeyAndVisible();
        }
    });
}

/// Show winit's window in the app's scene and make winit report all of it as its inner size. Call
/// once the window exists, before the first frame.
pub(super) fn cover_the_screen(handle: &impl HasWindowHandle) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let window = winit_window(handle);
    if let (Some(window), Some(scene)) = (&window, active_scene(mtm))
        && window.windowScene().is_none()
    {
        window.setWindowScene(Some(&scene));
        window.makeKeyAndVisible();
    }
    let Some(class) = AnyClass::get(c"WinitUIWindow") else {
        log::warn!("winit's window class was not found");
        return;
    };
    // SAFETY: the function has the signature of `-[UIView safeAreaInsets]`, which the encoding
    // describes: it returns a UIEdgeInsets (four doubles) and takes only the receiver and the
    // selector. The class is winit's own UIWindow subclass, which doesn't define the method.
    let added = unsafe {
        let imp: Imp = std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel) -> UIEdgeInsets, Imp>(no_insets);
        objc2::ffi::class_addMethod(std::ptr::from_ref(class).cast_mut(), sel!(safeAreaInsets), imp, c"{UIEdgeInsets=dddd}16@0:8".as_ptr())
    };
    if !added.as_bool() {
        log::warn!("the window keeps its safe area");
    }
    // The surface may have been made for the smaller size: lay out again, which reports the new one.
    if let Some(view) = window.and_then(|w| w.rootViewController()).and_then(|c| c.viewIfLoaded()) {
        view.setNeedsLayout();
    }
}

/// Keep the window as large as its scene and read what the system covers of it. `dark_top` is
/// whether the app draws something dark behind the status bar, whose symbols then turn light;
/// `dark_app` is the app's own theme. Call once a frame. True when the covered part or the
/// system's appearance changed.
pub(super) fn fit(dark_top: bool, dark_app: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(scene) = active_scene(mtm) else { return false };
    let style = |dark| if dark { UIUserInterfaceStyle::Dark } else { UIUserInterfaceStyle::Light };
    APP_STYLE.set(style(dark_app));
    WINDOWS.with_borrow_mut(|slot| {
        let Some(drawing) = slot.as_ref().map(|w| w.drawing.clone()).or_else(|| scene.keyWindow()) else { return false };
        let windows = slot.get_or_insert_with(|| {
            let probe = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), &scene);
            // UIKit rotates a controller's view with the scene. Its safe area then
            // puts a landscape phone's cutout at the side of the drawing.
            probe.setRootViewController(Some(&UIViewController::new(mtm)));
            probe.setWindowLevel(-1.0);
            probe.setUserInteractionEnabled(false);
            probe.setHidden(false);
            Windows { probe, drawing }
        });
        let full = if objc2::available!(ios = 26.0) {
            scene.effectiveGeometry().coordinateSpace(mtm).bounds()
        } else {
            // SAFETY: Before iOS 26 UIWindowScene exposes its coordinateSpace directly.
            let space: Retained<ProtocolObject<dyn UICoordinateSpace>> = unsafe { objc2::msg_send![&*scene, coordinateSpace] };
            space.bounds()
        };
        for window in [&windows.probe, &windows.drawing] {
            if window.frame() != full {
                window.setFrame(full);
            }
        }
        if windows.drawing.overrideUserInterfaceStyle() != style(dark_top) {
            windows.drawing.setOverrideUserInterfaceStyle(style(dark_top));
        }
        let Some(view) = windows.probe.rootViewController().and_then(|c| c.viewIfLoaded()) else { return false };
        view.layoutIfNeeded();
        let mut inset = view.safeAreaInsets();
        let display = scene.screen().bounds();
        if full.size.width + 1.0 < display.size.width || full.size.height + 1.0 < display.size.height {
            // A resized iPad window overlays its window controls on the upper left.
            inset.top += 40.0;
        }
        // SAFETY: the traits are read on the main thread, where UIKit changes them.
        let dark = unsafe { windows.probe.traitCollection().userInterfaceStyle() } == UIUserInterfaceStyle::Dark;
        let now = Screen { insets: [inset.left, inset.top, inset.right, inset.bottom].map(|v| v as f32), dark };
        SCREEN.replace(Some(now)) != Some(now)
    })
}

/// What [`fit`] read in the last frame.
pub(super) fn screen() -> Option<Screen> {
    SCREEN.get()
}

/// Show `controller` in the app's theme: what it is presented from may be dark for the drawing.
pub(super) fn dress(controller: &UIViewController) {
    controller.setOverrideUserInterfaceStyle(APP_STYLE.get());
}

/// The part of the drawing window covered by a docked software keyboard, in UIKit points.
/// The system layout guide tracks the keyboard animation and ignores a floating iPad keyboard.
pub(super) fn keyboard_overlap() -> f32 {
    let Some(mtm) = MainThreadMarker::new() else { return 0.0 };
    let Some(view) = active_scene(mtm).and_then(|s| s.keyWindow()).and_then(|w| w.rootViewController()).and_then(|c| c.viewIfLoaded()) else {
        return 0.0;
    };
    let keyboard = view.keyboardLayoutGuide();
    // With a hardware or hidden keyboard the guide must collapse to the view bottom:
    // the home indicator's strip is counted by fit().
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
