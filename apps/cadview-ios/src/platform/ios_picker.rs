//! The system document picker (UIDocumentPickerViewController).
//!
//! The only module of the app that allows unsafe code (see the crate's Cargo.toml): declaring an
//! Objective-C class for the picker's delegate takes `unsafe impl` and `#[unsafe(method)]`, where
//! we promise that the Rust signatures match UIKit's. Everything else here uses objc2's safe API.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController, UIViewController, UIWindowScene};
use objc2_uniform_type_identifiers::UTType;

/// Paths the delegate received, waiting for the app's next frame.
static PICKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Repaints the app when files arrive (the picker closing alone may not wake it).
static REPAINT: OnceLock<egui::Context> = OnceLock::new();

thread_local! {
    /// The picker holds its delegate weakly; this keeps the one delegate alive.
    static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the class adds no instance variables.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CADViewPickerDelegate"]
    struct PickerDelegate;

    // SAFETY: NSObjectProtocol has no required methods beyond NSObject's own.
    unsafe impl NSObjectProtocol for PickerDelegate {}

    // SAFETY: the selectors and argument types match UIDocumentPickerDelegate in UIKit's headers:
    // `documentPicker:didPickDocumentsAtURLs:` takes the controller and an NSArray<NSURL *>, and
    // `documentPickerWasCancelled:` takes the controller; both return void.
    unsafe impl UIDocumentPickerDelegate for PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _controller: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let paths: Vec<PathBuf> = urls.iter().filter_map(|url| url.path()).map(|p| PathBuf::from(p.to_string())).collect();
            log::info!("picked {} file(s)", paths.len());
            if let Ok(mut picked) = PICKED.lock() {
                picked.extend(paths);
            }
            if let Some(ctx) = REPAINT.get() {
                ctx.request_repaint();
            }
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _controller: &UIDocumentPickerViewController) {
            log::info!("file picker cancelled");
        }
    }
);

impl PickerDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `init` is NSObject's designated initializer and the class adds no state to set up.
        unsafe { msg_send![super(this), init] }
    }
}

/// The view controller to present the picker from: the root controller of the app's key window,
/// or what it already presents.
fn presenter(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let app = UIApplication::sharedApplication(mtm);
    let scenes = app.connectedScenes();
    let window = scenes.iter().filter_map(|scene| scene.downcast::<UIWindowScene>().ok()).find_map(|scene| scene.keyWindow().or_else(|| scene.windows().firstObject()))?;
    let root = window.rootViewController()?;
    Some(root.presentedViewController().unwrap_or(root))
}

/// Show the picker for DWG and DXF files. Picked files are copied for the app ("asCopy"), so no
/// security-scoped access is needed to read them.
pub fn show(ctx: &egui::Context) {
    let _ = REPAINT.set(ctx.clone());
    let Some(mtm) = MainThreadMarker::new() else {
        log::warn!("the file picker can only be shown from the main thread");
        return;
    };
    let types: Vec<Retained<UTType>> = ["dwg", "dxf", "shx"].iter().filter_map(|ext| UTType::typeWithFilenameExtension(&NSString::from_str(ext))).collect();
    if types.is_empty() {
        log::warn!("no content types for DWG or DXF");
        return;
    }
    let types = NSArray::from_retained_slice(&types);
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(UIDocumentPickerViewController::alloc(mtm), &types, true);
    picker.setAllowsMultipleSelection(true);
    let delegate = DELEGATE.with(|d| d.borrow_mut().get_or_insert_with(|| PickerDelegate::new(mtm)).clone());
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    match presenter(mtm) {
        Some(presenter) => presenter.presentViewController_animated_completion(&picker, true, None),
        None => log::warn!("no window to show the file picker from"),
    }
}

/// Files picked since the last call.
pub fn take() -> Vec<PathBuf> {
    PICKED.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
}
