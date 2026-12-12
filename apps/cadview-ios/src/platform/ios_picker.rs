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
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSArray, NSDictionary, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{UIApplication, UIApplicationDelegate, UIDocumentPickerDelegate, UIDocumentPickerViewController, UIViewController, UIWindowScene};
use objc2_uniform_type_identifiers::UTType;

/// Paths the delegate received, waiting for the app's next frame.
static PICKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Results from document URLs handed directly to this application by iOS.
static SHARED: Mutex<Vec<Result<PathBuf, String>>> = Mutex::new(Vec::new());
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

    // SAFETY: UIKit supplies the UIApplication, file URL and documented options dictionary
    // for this selector on the main thread. This app uses winit's UIApplication lifecycle.
    unsafe impl UIApplicationDelegate for PickerDelegate {
        #[unsafe(method(application:openURL:options:))]
        unsafe fn open_url(&self, _app: &UIApplication, url: &NSURL, _options: &NSDictionary<NSString, AnyObject>) -> bool {
            Self::accept_url(url)
        }
    }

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
    fn accept_url(url: &NSURL) -> bool {
        if !url.isFileURL() {
            return false;
        }
        let Some(source) = url.path().map(|p| PathBuf::from(p.to_string())) else { return false };
        if !cadcraft_ui_touch::is_drawing(&source) {
            return false;
        }
        // SAFETY: the supplied file URL remains alive until the balanced stop below.
        let scoped = unsafe { url.startAccessingSecurityScopedResource() };
        let result = super::documents_dir().ok_or_else(|| "Documents folder unavailable.".to_owned()).and_then(|dir| {
            let parent = source.parent().and_then(|p| p.canonicalize().ok());
            let canonical = dir.canonicalize().map_err(|e| e.to_string())?;
            if parent.as_deref() == Some(&canonical) {
                source.file_name().map(|name| dir.join(name)).ok_or_else(|| "Missing drawing name.".to_owned())
            } else {
                let inbox = canonical.join("Inbox");
                super::import(&source, &dir, parent.as_deref() == Some(&inbox))
            }
        });
        if scoped {
            // SAFETY: this balances the successful start for this URL above.
            unsafe { url.stopAccessingSecurityScopedResource() };
        }
        let ok = result.is_ok();
        if let Ok(mut files) = SHARED.lock() {
            files.push(result);
        }
        if let Some(ctx) = REPAINT.get() {
            ctx.request_repaint();
        }
        ok
    }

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
    let window = scenes
        .iter()
        .filter_map(|scene| scene.downcast::<UIWindowScene>().ok())
        .find_map(|scene| scene.keyWindow().or_else(|| scene.windows().firstObject()))?;
    let root = window.rootViewController()?;
    Some(root.presentedViewController().unwrap_or(root))
}

/// Show the picker for drawings and SHX font files. Picked files are copied for the app ("asCopy"), so no
/// security-scoped access is needed to read them.
pub fn show(ctx: &egui::Context) {
    let _ = REPAINT.set(ctx.clone());
    let Some(mtm) = MainThreadMarker::new() else {
        log::warn!("the file picker can only be shown from the main thread");
        return;
    };
    let types: Vec<Retained<UTType>> =
        ["dwg", "dxf", "shx"].iter().filter_map(|ext| UTType::typeWithFilenameExtension(&NSString::from_str(ext))).collect();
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

pub(super) fn receive_urls(ctx: &egui::Context) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let _ = REPAINT.set(ctx.clone());
    let delegate = DELEGATE.with(|d| d.borrow_mut().get_or_insert_with(|| PickerDelegate::new(mtm)).clone());
    let app = UIApplication::sharedApplication(mtm);
    // SAFETY: winit starts UIApplicationMain without a delegate. DELEGATE keeps this
    // main-thread object alive for the application's lifetime, including between picker calls.
    unsafe { app.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
}

pub(super) fn take_shared() -> Vec<Result<PathBuf, String>> {
    SHARED.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
}

/// Present the system activity or print controller for an actual, completed file.
pub(super) fn present_file(path: &std::path::Path, print: bool) -> Result<(), String> {
    use cadcraft_ui_egui::i18n::t;
    use objc2_ui_kit::{UIActivityViewController, UIPrintInteractionController};
    let mtm = MainThreadMarker::new().ok_or_else(|| t("Requires the main thread.").to_owned())?;
    let controller = presenter(mtm).ok_or_else(|| t("No window available.").to_owned())?;
    let view = controller.view().ok_or_else(|| t("No window available.").to_owned())?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str().filter(|_| path.is_file()).ok_or_else(|| t("File unavailable.").to_owned())?));
    let mut anchor = view.bounds();
    anchor.origin.x += anchor.size.width / 2.0;
    anchor.origin.y += anchor.size.height / 2.0;
    anchor.size.width = 1.0;
    anchor.size.height = 1.0;
    if print {
        if !UIPrintInteractionController::isPrintingAvailable(mtm) || !UIPrintInteractionController::canPrintURL(&url, mtm) {
            return Err(t("Printing is unavailable for this file.").into());
        }
        let panel = UIPrintInteractionController::sharedPrintController(mtm);
        // SAFETY: UIKit accepts a printable file URL and a null optional completion block.
        let opened = unsafe {
            panel.setPrintingItem(Some(&url));
            panel.presentFromRect_inView_animated_completionHandler(anchor, &view, true, std::ptr::null_mut())
        };
        if !opened {
            return Err(t("Could not open the print dialog.").into());
        }
    } else {
        let items = NSArray::<AnyObject>::from_slice(&[&url]);
        // SAFETY: NSURL is a supported activity item. There are no custom activities.
        let panel =
            unsafe { UIActivityViewController::initWithActivityItems_applicationActivities(UIActivityViewController::alloc(mtm), &items, None) };
        if let Some(popover) = panel.popoverPresentationController() {
            popover.setSourceView(Some(&view));
            popover.setSourceRect(anchor);
        }
        controller.presentViewController_animated_completion(&panel, true, None);
    }
    Ok(())
}
