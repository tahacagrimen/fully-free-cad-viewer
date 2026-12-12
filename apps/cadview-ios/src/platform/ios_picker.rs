//! The system document picker (UIDocumentPickerViewController).
//!
//! One of the two modules of the app that allow unsafe code (see the crate's Cargo.toml): declaring an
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
use objc2_ui_kit::{
    UIApplication, UIApplicationDelegate, UIDocumentPickerDelegate, UIDocumentPickerViewController, UIImage, UIImagePickerController,
    UIImagePickerControllerDelegate, UIImagePickerControllerInfoKey, UINavigationControllerDelegate, UIViewController, UIWindowScene,
};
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

    // SAFETY: every method of the protocol is optional.
    unsafe impl UINavigationControllerDelegate for PickerDelegate {}

    // SAFETY: the selector and argument types match UIImagePickerControllerDelegate: the picker
    // and a dictionary of its info keys.
    unsafe impl UIImagePickerControllerDelegate for PickerDelegate {
        #[unsafe(method(imagePickerController:didFinishPickingMediaWithInfo:))]
        fn did_pick_photo(&self, picker: &UIImagePickerController, info: &NSDictionary<UIImagePickerControllerInfoKey, AnyObject>) {
            // SAFETY: UIKit defines this key for the life of the process.
            let key = unsafe { objc2_ui_kit::UIImagePickerControllerOriginalImage };
            match info.objectForKey(key).and_then(|image| image.downcast::<UIImage>().ok()).and_then(|image| photo_file(&image)) {
                Some(path) => {
                    if let Ok(mut picked) = PICKED.lock() {
                        picked.push(path);
                    }
                }
                None => log::warn!("the chosen photo could not be read"),
            }
            picker.dismissViewControllerAnimated_completion(true, None);
            if let Some(ctx) = REPAINT.get() {
                ctx.request_repaint();
            }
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
    const EXTENSIONS: [&str; 8] = ["dwg", "dxf", "shx", "stl", "obj", "ifc", "step", "stp"];
    let _ = REPAINT.set(ctx.clone());
    let Some(mtm) = MainThreadMarker::new() else {
        log::warn!("the file picker can only be shown from the main thread");
        return;
    };
    let types: Vec<Retained<UTType>> = EXTENSIONS.iter().filter_map(|ext| UTType::typeWithFilenameExtension(&NSString::from_str(ext))).collect();
    if types.is_empty() {
        log::warn!("no content types for DWG or DXF");
        return;
    }
    let types = NSArray::from_retained_slice(&types);
    let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(UIDocumentPickerViewController::alloc(mtm), &types, true);
    picker.setAllowsMultipleSelection(true);
    let delegate = DELEGATE.with(|d| d.borrow_mut().get_or_insert_with(|| PickerDelegate::new(mtm)).clone());
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    super::ios_window::dress(&picker);
    match presenter(mtm) {
        Some(presenter) => presenter.presentViewController_animated_completion(&picker, true, None),
        None => log::warn!("no window to show the file picker from"),
    }
}
/// Show the photo library. The chosen photo arrives as a JPEG through [`take`]. The picker runs
/// outside the app, which sees only that photo and needs no permission for the library.
pub(crate) fn pick_photo(ctx: &egui::Context) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let _ = REPAINT.set(ctx.clone());
    // Its source is the library unless another one is set.
    let picker = UIImagePickerController::new(mtm);
    let delegate = DELEGATE.with(|d| d.borrow_mut().get_or_insert_with(|| PickerDelegate::new(mtm)).clone());
    // SAFETY: the object implements both delegate protocols, and DELEGATE outlives the picker.
    unsafe { picker.setDelegate(Some(&delegate)) };
    super::ios_window::dress(&picker);
    match presenter(mtm) {
        Some(presenter) => presenter.presentViewController_animated_completion(&picker, true, None),
        None => log::warn!("no window to show the photo library from"),
    }
}

/// The photo as a JPEG in the temporary folder, compressed enough to fit in a drawing.
fn photo_file(image: &UIImage) -> Option<PathBuf> {
    const MOST: usize = 6 * 1024 * 1024;
    let data = [0.85, 0.5, 0.2].iter().filter_map(|quality| image.jpeg_representation(*quality)).find(|data| data.len() <= MOST)?;
    let path = std::env::temp_dir().join("photo.jpg");
    std::fs::write(&path, data.to_vec()).ok()?;
    Some(path)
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
        super::ios_window::dress(&panel);
        controller.presentViewController_animated_completion(&panel, true, None);
    }
    Ok(())
}

use cadcraft_ui_egui::i18n::t;
use objc2::{AnyThread, DefinedClass};
use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioRecorder, AVAudioSession, AVAudioSessionCategoryPlayAndRecord};
use objc2_foundation::NSNumber;
use objc2_ui_kit::{UIDocumentInteractionController, UIDocumentInteractionControllerDelegate};

struct Recording {
    recorder: Retained<AVAudioRecorder>,
    directory: tempfile::TempDir,
}
thread_local! {
    static RECORDING:RefCell<Option<Recording>>=const{RefCell::new(None)};
    static PREVIEW:RefCell<Option<(Retained<UIDocumentInteractionController>,Retained<PreviewDelegate>,tempfile::TempDir)>>=const{RefCell::new(None)};
}
define_class!(
    // SAFETY: The delegate owns a retained UIViewController and is used on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind=MainThreadOnly]
    #[ivars=Retained<UIViewController>]
    #[name="CADViewMediaPreviewDelegate"]
    struct PreviewDelegate;
    // SAFETY: NSObject provides the protocol's required methods.
    unsafe impl NSObjectProtocol for PreviewDelegate {}
    // SAFETY: The selector returns the retained presenting controller UIKit expects.
    unsafe impl UIDocumentInteractionControllerDelegate for PreviewDelegate {
        #[unsafe(method_id(documentInteractionControllerViewControllerForPreview:))]
        fn preview_controller(&self,_controller:&UIDocumentInteractionController)->Retained<UIViewController>{self.ivars().clone()}
    }
);

pub(crate) fn preview_media(format: &str, data: &[u8]) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or_else(|| t("Requires the main thread.").to_owned())?;
    let presenter = presenter(mtm).ok_or_else(|| t("No window available.").to_owned())?;
    let name = match format {
        "jpg" | "png" => format!("{}.{format}", t("Photo")),
        "m4a" => format!("{}.m4a", t("Voice note")),
        _ => return Err(t("Unknown attachment type.").into()),
    };
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join(name);
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let controller = UIDocumentInteractionController::interactionControllerWithURL(&url, mtm);
    let allocated = PreviewDelegate::alloc(mtm).set_ivars(presenter);
    // SAFETY: NSObject's initializer neither takes parameters nor changes the class.
    let delegate: Retained<PreviewDelegate> = unsafe { msg_send![super(allocated), init] };
    controller.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    if !controller.presentPreviewAnimated(true) {
        return Err(t("Could not preview the note.").into());
    }
    PREVIEW.with_borrow_mut(|s| *s = Some((controller, delegate, dir)));
    Ok(())
}

pub(crate) fn start_recording(ctx: &egui::Context) -> Result<(), String> {
    if RECORDING.with_borrow(Option::is_some) {
        return Err(t("A recording is already active.").into());
    }
    // SAFETY: The deployment target is iOS 17+, which provides this application singleton.
    let permission = unsafe { AVAudioApplication::sharedInstance().recordPermission() };
    if permission != AVAudioApplicationRecordPermission::Granted {
        if permission == AVAudioApplicationRecordPermission::Undetermined {
            let ctx = ctx.clone();
            let block = block2::RcBlock::new(move |_: objc2::runtime::Bool| ctx.request_repaint());
            // SAFETY: AVFAudio copies this block and invokes it once with the permission result.
            unsafe {
                AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block);
            }
            return Err(t("After allowing microphone access, tap Voice note again.").into());
        }
        return Err(t("Allow microphone access in Settings to record a note.").into());
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("Voice note.m4a");
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    // SAFETY: AVAudioSettings supplies these keys. Each required value is an NSNumber.
    let settings = unsafe {
        use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
        let Some(keys) = [AVFormatIDKey, AVSampleRateKey, AVNumberOfChannelsKey, AVEncoderBitRateKey].into_iter().collect::<Option<Vec<_>>>() else {
            return Err(t("Recording is unavailable.").into());
        };
        let values = [u32::from_be_bytes(*b"aac "), 24000, 1, 48000].map(NSNumber::numberWithUnsignedInt);
        NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[&values[0], &values[1], &values[2], &values[3]])
    };
    // SAFETY: The recorder gets a private, writable file URL and a typed settings dictionary.
    let recorder = unsafe { AVAudioRecorder::initWithURL_settings_error(AVAudioRecorder::alloc(), &url, &settings) }.map_err(|e| e.to_string())?;
    // SAFETY: This is the shared audio session. The recorder, session and file outlive capture.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        let category = AVAudioSessionCategoryPlayAndRecord.ok_or_else(|| t("Recording is unavailable.").to_owned())?;
        session.setCategory_error(category).map_err(|e| e.to_string())?;
        session.setActive_error(true).map_err(|e| e.to_string())?;
        if !recorder.recordForDuration(120.0) {
            let _ = session.setActive_error(false);
            return Err(t("Could not start recording.").into());
        }
    }
    RECORDING.with_borrow_mut(|slot| *slot = Some(Recording { recorder, directory: dir }));
    Ok(())
}

pub(crate) fn finish_recording() -> Result<Vec<u8>, String> {
    let r = RECORDING.with_borrow_mut(Option::take).ok_or_else(|| t("No recording is active.").to_owned())?;
    // SAFETY: Stopping flushes the recorder's owned URL before its directory is read.
    unsafe {
        r.recorder.stop();
        let _ = AVAudioSession::sharedInstance().setActive_error(false);
    }
    super::read_media(&r.directory.path().join("Voice note.m4a"))
}

pub(crate) fn poll_recording(keep: bool) -> Option<Result<Vec<u8>, String>> {
    // SAFETY: The retained recorder is accessed only on the thread which created it.
    let stopped = RECORDING.with_borrow(|s| s.as_ref().is_some_and(|r| !keep || unsafe { !r.recorder.isRecording() }));
    if !stopped {
        return None;
    }
    let result = finish_recording();
    keep.then_some(result)
}
