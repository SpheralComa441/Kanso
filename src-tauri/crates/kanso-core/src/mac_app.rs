//! What Kanso asks macOS about its own window, its own pages and its own app, where Tauri has
//! no word for it: when full screen has really begun or ended, whether a page is still on its
//! way, that a pop-up was closed by its own page, and coming to the front of another app.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, AllocAnyThread, DefinedClass};
use objc2_app_kit::{
    NSRunningApplication, NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{NSBundle, NSNotification, NSNotificationCenter};
use std::ffi::c_void;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

define_class!(
    // SAFETY: NSObject asks nothing of the classes made from it.
    #[unsafe(super(NSObject))]
    #[name = "KansoFullScreenObserver"]
    #[ivars = Box<dyn Fn(bool)>]
    struct FullScreenObserver;

    impl FullScreenObserver {
        #[unsafe(method(entered:))]
        fn entered(&self, _notification: &NSNotification) {
            (self.ivars())(true);
        }

        #[unsafe(method(left:))]
        fn left(&self, _notification: &NSNotification) {
            (self.ivars())(false);
        }
    }
);

/// Tells each time `window` has finished going into full screen (`true`) or out of it
/// (`false`), whoever asked for it: both take the time of an animation, and nothing else says
/// when it is over. For the main window, which is there as long as Kanso runs: it is never
/// told to stop.
///
/// # Safety
/// `window` is an `NSWindow` that is alive. On the main thread, on which `told` is called too.
pub unsafe fn watch_full_screen(window: *mut c_void, told: impl Fn(bool) + 'static) {
    let observer = FullScreenObserver::alloc().set_ivars(Box::new(told));
    // SAFETY: `init` of NSObject, on an object just allocated.
    let observer: Retained<FullScreenObserver> = unsafe { msg_send![super(observer), init] };
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the two methods are the ones above and take a notification; the window is alive.
    unsafe {
        let window = window.cast::<AnyObject>().as_ref();
        center.addObserver_selector_name_object(
            &observer,
            sel!(entered:),
            Some(NSWindowDidEnterFullScreenNotification),
            window,
        );
        center.addObserver_selector_name_object(
            &observer,
            sel!(left:),
            Some(NSWindowDidExitFullScreenNotification),
            window,
        );
    }
    // The center does not keep the observer: it lives until the end on its own
    std::mem::forget(observer);
}

/// Whether a page is on its way to `web_view`. One that could not be reached is no longer so,
/// and WebKit shows nothing in its place and says nothing.
///
/// # Safety
/// `web_view` is a `WKWebView` that is alive. On the main thread.
pub unsafe fn is_loading(web_view: *mut c_void) -> bool {
    // SAFETY: a property of every web view, read where it may be.
    unsafe { msg_send![&*web_view.cast::<AnyObject>(), isLoading] }
}

struct Closing {
    /// The delegate the web view had, which goes on answering for everything else.
    before: Retained<AnyObject>,
    told: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject asks nothing of the classes made from it.
    #[unsafe(super(NSObject))]
    #[name = "KansoPopUpDelegate"]
    #[ivars = Closing]
    struct PopUpDelegate;

    impl PopUpDelegate {
        #[unsafe(method(webViewDidClose:))]
        fn closed(&self, _web_view: &AnyObject) {
            (self.ivars().told)();
        }

        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            // SAFETY: a question every object answers.
            selector == sel!(webViewDidClose:) || unsafe { msg_send![&*self.ivars().before, respondsToSelector: selector] }
        }

        #[unsafe(method(forwardingTargetForSelector:))]
        fn target(&self, _selector: Sel) -> *mut AnyObject {
            Retained::as_ptr(&self.ivars().before).cast_mut()
        }
    }

    unsafe impl NSObjectProtocol for PopUpDelegate {}
);

/// Tells when the page in `web_view`, a pop-up, closes its own window (`window.close()`): the
/// window is ours, and WebKit leaves closing it to us.
///
/// # Safety
/// `web_view` is a `WKWebView` that is alive. On the main thread, on which `told` is called too.
pub unsafe fn when_its_page_closes_it(web_view: *mut c_void, told: impl Fn() + 'static) {
    // Its address is what tells this association from any other
    static KEY: u8 = 0;
    // SAFETY: `UIDelegate` is a property of every web view. It does not keep its delegate, so
    // the delegate is tied to the view, and goes when the view does.
    unsafe {
        let web_view = &mut *web_view.cast::<AnyObject>();
        let before: Option<Retained<AnyObject>> = msg_send![&*web_view, UIDelegate];
        let Some(before) = before else {
            return;
        };
        let delegate = PopUpDelegate::alloc().set_ivars(Closing { before, told: Box::new(told) });
        let delegate: Retained<PopUpDelegate> = msg_send![super(delegate), init];
        objc2::ffi::objc_setAssociatedObject(
            web_view,
            std::ptr::from_ref(&KEY).cast(),
            Retained::as_ptr(&delegate).cast_mut().cast(),
            objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
        let _: () = msg_send![&*web_view, setUIDelegate: &*delegate];
    }
}

/// Whether Kanso is the app in front.
pub fn is_in_front() -> bool {
    NSRunningApplication::currentApplication().isActive()
}

/// Asks the system to open Kanso, which is open: this is how an app behind another comes
/// forward when asking for it by itself was not enough. Answers whether it could be asked: a
/// copy that is not in an app (`tauri dev`) has nothing to open.
pub fn open_itself() -> bool {
    let bundle = NSBundle::mainBundle().bundleURL();
    let is_an_app = bundle.path().is_some_and(|path| crate::mac_bundle::is_app_path(Path::new(&path.to_string())));
    if is_an_app {
        let configuration = NSWorkspaceOpenConfiguration::configuration();
        configuration.setActivates(true);
        NSWorkspace::sharedWorkspace().openApplicationAtURL_configuration_completionHandler(&bundle, &configuration, None);
    }
    is_an_app
}

/// Whether what is at `path` belongs to another user of this Mac. A link is looked at, not what it
/// leads to. Nothing there is nobody's.
pub fn is_another_users(path: &Path) -> bool {
    // SAFETY: a question without arguments, that cannot fail.
    let me = unsafe { libc::geteuid() };
    std::fs::symlink_metadata(path).is_ok_and(|there| there.uid() != me)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::ClassType;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Any object will do for a window: only what is said about it counts here.
    fn object() -> Retained<NSObject> {
        NSObject::new()
    }

    fn pointer(object: &Retained<NSObject>) -> *mut c_void {
        Retained::as_ptr(object).cast_mut().cast()
    }

    #[test]
    fn full_screen_is_told_when_it_has_begun_and_ended_and_for_that_window_alone() {
        let (window, other) = (object(), object());
        let told = Rc::new(RefCell::new(Vec::new()));
        let telling = Rc::clone(&told);
        // SAFETY: an object that is alive, and notifications posted on this same thread.
        unsafe { watch_full_screen(pointer(&window), move |entered| telling.borrow_mut().push(entered)) };

        let center = NSNotificationCenter::defaultCenter();
        for (what, of) in [
            (unsafe { NSWindowDidEnterFullScreenNotification }, &window),
            (unsafe { NSWindowDidExitFullScreenNotification }, &other),
            (unsafe { NSWindowDidExitFullScreenNotification }, &window),
        ] {
            // SAFETY: an object that is alive, as the notification wants.
            unsafe { center.postNotificationName_object(what, Some(of)) };
        }
        assert_eq!(*told.borrow(), [true, false]);
    }

    define_class!(
        // SAFETY: NSObject asks nothing of the classes made from it.
        #[unsafe(super(NSObject))]
        #[name = "KansoTestDelegate"]
        struct TestDelegate;

        impl TestDelegate {
            #[unsafe(method(whoAnswers))]
            fn who_answers(&self) -> *const Self {
                self
            }
        }
    );

    define_class!(
        // SAFETY: NSObject asks nothing of the classes made from it.
        #[unsafe(super(NSObject))]
        #[name = "KansoTestWebView"]
        #[ivars = RefCell<Option<Retained<AnyObject>>>]
        struct TestWebView;

        impl TestWebView {
            #[unsafe(method(UIDelegate))]
            fn delegate(&self) -> *mut AnyObject {
                self.ivars().borrow().as_ref().map_or(std::ptr::null_mut(), |it| Retained::as_ptr(it).cast_mut())
            }

            #[unsafe(method(setUIDelegate:))]
            fn set_delegate(&self, delegate: &AnyObject) {
                // SAFETY: an object that is alive, kept once more.
                *self.ivars().borrow_mut() = unsafe { Retained::retain(std::ptr::from_ref(delegate).cast_mut()) };
            }
        }
    );

    #[test]
    fn a_pop_up_closed_by_its_page_is_told_and_the_delegate_it_had_goes_on_answering() {
        // SAFETY: objects of the two classes above, used on this thread alone, whose methods
        // have the types they are called with.
        unsafe {
            let before: Retained<AnyObject> = msg_send![TestDelegate::class(), new];
            let view = TestWebView::alloc().set_ivars(RefCell::new(Some(before.clone())));
            let view: Retained<TestWebView> = msg_send![super(view), init];
            let closed = Rc::new(RefCell::new(0));
            let telling = Rc::clone(&closed);
            when_its_page_closes_it(Retained::as_ptr(&view).cast_mut().cast(), move || *telling.borrow_mut() += 1);

            let delegate: Retained<AnyObject> = msg_send![&view, UIDelegate];
            let responds = |selector: Sel| -> bool { msg_send![&delegate, respondsToSelector: selector] };
            assert!(responds(sel!(webViewDidClose:)) && responds(sel!(whoAnswers)) && !responds(sel!(unheardOf)));
            // Through the system, as WebKit calls it: the method is not one of the new delegate
            let who: *const AnyObject = msg_send![&delegate, performSelector: sel!(whoAnswers)];
            assert_eq!((who, *closed.borrow()), (Retained::as_ptr(&before), 0));
            let _: () = msg_send![&delegate, webViewDidClose: &*view];
            assert_eq!(*closed.borrow(), 1);
        }
    }

    #[test]
    fn what_another_user_left_is_told_from_ones_own() {
        let folder = tempfile::tempdir().unwrap();
        let mine = folder.path().join("mine");
        std::fs::write(&mine, "").unwrap();
        assert!(!is_another_users(&mine));
        assert!(!is_another_users(&folder.path().join("missing")));
        // `/tmp` is a link, and the system's
        assert!(is_another_users(Path::new("/tmp")) && is_another_users(Path::new("/etc/hosts")));
        std::os::unix::fs::symlink("/etc/hosts", folder.path().join("link")).unwrap();
        assert!(!is_another_users(&folder.path().join("link")));
    }

    #[test]
    fn a_program_that_is_not_in_an_app_has_nothing_to_open() {
        assert!(!open_itself());
    }
}
