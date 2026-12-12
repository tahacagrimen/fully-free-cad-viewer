//! The app's scene delegate. iOS 27 ends an app built with its SDK at launch when it doesn't adopt
//! the scene life cycle, which winit 0.30 doesn't know: it makes its window without a scene, and
//! UIKit then never shows it. The delegate hands the scene to [`super::ios_window`], which puts
//! winit's window in it, and takes the drawings other apps open with this one. Info.plist names
//! the class.
#![allow(unsafe_code)]

use objc2::rc::Retained;
use objc2::{ClassType, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSObject, NSObjectProtocol, NSSet};
use objc2_ui_kit::{UIOpenURLContext, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate, UISceneSession, UIWindowSceneDelegate};

define_class!(
    // SAFETY: UIResponder has no subclassing requirements; the class adds no instance variables.
    #[unsafe(super(UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CADViewSceneDelegate"]
    struct SceneDelegate;

    // SAFETY: NSObjectProtocol has no required methods beyond NSObject's own.
    unsafe impl NSObjectProtocol for SceneDelegate {}

    // SAFETY: the selectors and argument types match UISceneDelegate in UIKit's headers, and
    // UIKit calls them on the main thread.
    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn connect(&self, scene: &UIScene, _session: &UISceneSession, options: &UISceneConnectionOptions) {
            // At launch there is no window yet. Later the system may have dropped the scene of an
            // app in the background, and the window moves to the new one.
            super::ios_window::enter(scene);
            // SAFETY: the getter takes no arguments and returns an NSSet of UIOpenURLContext. UIKit
            // declares it non-null but returns null when there is nothing to open.
            let contexts: Option<Retained<NSSet<UIOpenURLContext>>> = unsafe { msg_send![options, URLContexts] };
            if let Some(contexts) = contexts {
                take_urls(&contexts);
            }
        }

        #[unsafe(method(scene:openURLContexts:))]
        fn open_urls(&self, _scene: &UIScene, contexts: &NSSet<UIOpenURLContext>) {
            take_urls(contexts);
        }
    }

    // SAFETY: every method of the protocol is optional.
    unsafe impl UIWindowSceneDelegate for SceneDelegate {}
);

fn take_urls(contexts: &NSSet<UIOpenURLContext>) {
    for context in contexts {
        super::ios_picker::accept_url(&context.URL());
    }
}

/// Make the class known, so UIKit finds it by the name in Info.plist. Call before the app starts.
pub(super) fn register() {
    let _ = SceneDelegate::class();
}
