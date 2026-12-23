//! The hidden web view: the system's own (WebKit's `WKWebView`), in no
//! window, holding the one page that runs the Linux machines
//! (`page.html`). Made the first time a machine is needed, on the main
//! thread, and kept for as long as a machine runs in it. When the last one
//! has stopped the view is let go of, and the system ends the processes it
//! ran the page in: a page keeps the memory its machines took (several
//! hundred MB, measured) long after they stopped, and a new view costs a
//! fraction of a second. The page says when a machine has stopped
//! (`stopped`), and the view is kept until then: a machine with a disk
//! writes what it still holds to it as it stops. A page that does not say
//! so within `STOPS_WITHIN` is let go of all the same.
//!
//! ```text
//!   any thread ── tell(call) ──► the main thread's queue ──► the view, made now when there is none
//!                                                              │ the page is loaded?  run the script
//!                                                              │ not yet?             it waits, in order
//!                                                              └ the last machine was stopped? the view is let go of
//!   the page ── asks dry-kernel://app/…  ──► Files     ──► files::answer, from the disk
//!            ── postMessage(JSON text)   ──► Messages  ──► calls::read ──► kernel_host::heard
//!   the view ── its process ended, or the page did not load ──► Watching ──► Said::Lost
//! ```
//!
//! Only the main thread. WebKit's objects may be used on no other, so
//! everything here runs there: `tell` hands the script over to the main
//! thread's queue (`dispatch_async`, through `dispatch2`) and comes back
//! at once, and the three objects WebKit calls are called by it on the
//! main thread. The queue keeps the order: what was told first runs first.
//!
//! Three small Objective-C classes are made here, because WebKit calls
//! back through objects of its own kind: `Files` answers the page's asks
//! for a file, `Messages` takes what the page says, and `Watching` hears
//! when the page is lost. (`define_class!` writes such a class in Rust.)
//!
//! Nothing here is AppKit's own, only WebKit's and Foundation's, so the
//! same file can serve an iPhone's app later; on a Mac a web view happens
//! to be a view of AppKit's, which its bindings ask for.
//!
//! A page in no window may be slowed by the system, or put to sleep. The
//! machines must answer a key at once, so the view asks for neither
//! (`WKInactiveSchedulingPolicy::None`, which macOS has since 14). That
//! keeps it from sleep only: two seconds after it was loaded the page's
//! process was still put at the lowest priority (4, measured with
//! `ps -M`), and on a busy Mac a machine then stood still for minutes. So
//! one script that never ends runs in it as well (`keep_awake`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSData, NSDictionary, NSError, NSHTTPURLResponse, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKInactiveSchedulingPolicy, WKNavigation, WKNavigationDelegate, WKScriptMessage, WKScriptMessageHandler, WKURLSchemeHandler, WKURLSchemeTask, WKUserContentController,
    WKWebView, WKWebViewConfiguration,
};

use super::calls::{self, Call, Said};
use super::files;

/// How long a page may take to load before it is given up: it is read
/// from this Mac's own disk, in a fraction of a second.
const LOADS_WITHIN: Duration = Duration::from_secs(20);

/// How long a page may take to say its last machine has stopped before it
/// is let go of anyway: the machine is given ten seconds to write its disk.
const STOPS_WITHIN: Duration = Duration::from_secs(20);

/// The view, and what must live as long as it does.
struct View {
    /// Its number: each view made has another, so what an earlier one's
    /// page still says is not taken for this one's.
    number: u64,
    web: Retained<WKWebView>,
    /// Whether the page is loaded, and takes calls.
    ready: bool,
    /// The scripts told before it was, in order.
    waiting: Vec<String>,
    /// The ids whose machine the page was told to make, and not yet to
    /// stop: with none left, the view is let go of.
    machines: BTreeSet<String>,
    /// The ids whose machine the page was told to stop, and has not yet
    /// said it stopped: one with a disk is writing it still.
    stopping: BTreeSet<String>,
    /// A machine of it has stopped, or it was made only to be asked
    /// something: it is let go of once it runs no machine, none is
    /// stopping, and nothing asked of it waits.
    rests: bool,
    /// A web view does not keep the object that watches it: kept here.
    _watching: Retained<Watching>,
}

thread_local! {
    /// The app's one view: the main thread's, as everything of WebKit's is.
    // (`thread_local`: a value each thread has its own of; only the main
    // thread ever puts one here.)
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
    /// The number of the last view made.
    static MADE: Cell<u64> = const { Cell::new(0) };
}

/// Tell the page to do `call`, from any thread: it is handed to the main
/// thread, and this comes back at once. The first call that needs a
/// machine makes the view.
pub fn tell(call: Call) {
    // (`move`: the work takes the call with it to the main thread.)
    DispatchQueue::main().exec_async(move || told(call));
}

/// On the main thread: run `call` in the page, or keep it until the page
/// is loaded. A call that only reaches what a page already runs is let go
/// when there is no page: nothing is there to type into, stop or list.
fn told(call: Call) {
    let Some(main) = MainThreadMarker::new() else { return };
    let has_view = VIEW.with(|view| view.borrow().is_some());
    if !has_view {
        if !call.needs_a_machine() {
            if let Call::Ask { asked, what, .. } = call {
                // With no page there is no machine: what the page itself
                // would say of none.
                let none = if what == "kernels" { "[]" } else { "null" };
                super::heard(&super::in_the_app(), Said::Answer { asked, came: Ok(none.to_string()) });
            }
            return;
        }
        match make(main) {
            Ok(made) => VIEW.with(|view| *view.borrow_mut() = Some(made)),
            Err(why) => return super::heard(&super::in_the_app(), Said::Lost(why)),
        }
    }
    let rests = VIEW.with(|view| {
        let mut view = view.borrow_mut();
        let Some(view) = view.as_mut() else { return false };
        match &call {
            Call::Open { id, .. } => {
                view.machines.insert(id.clone());
                view.rests = false;
            }
            // (An instance's machine is made by its first tool, and kept
            // until it is stopped. `given`: the id comes first.)
            Call::Ask { what: "run" | "equip", given, .. } => {
                view.machines.extend(given.first().cloned());
                view.rests = false;
            }
            // The page says when it has stopped (`rest`, below); should it
            // never say so, the view is let go of after a while all the same.
            Call::Stop { id } => {
                if view.machines.remove(id) {
                    view.stopping.insert(id.clone());
                }
                let number = view.number;
                if view.machines.is_empty()
                    && let Ok(when) = DispatchTime::try_from(STOPS_WITHIN)
                {
                    let _ = DispatchQueue::main().after(when, move || given_up(number));
                }
            }
            // A page made only to be asked of its disks is let go of again.
            Call::Rest => return true,
            Call::Type { .. } | Call::Resize { .. } | Call::Ask { .. } | Call::Net(_) => {}
        }
        match view.ready {
            true => run(&view.web, &call.script()),
            false => view.waiting.push(call.script()),
        }
        false
    });
    if let Some(number) = VIEW.with(|view| view.borrow().as_ref().map(|view| view.number)).filter(|_| rests) {
        rest(number, None);
    }
}

/// The machine `stopped` of the view `number` has stopped (`None`: the
/// view was only asked something): from now on the view is let go of as
/// soon as no machine is left in it, none is stopping still, and nothing
/// asked of it waits. A view made since is another view.
fn rest(number: u64, stopped: Option<&str>) {
    VIEW.with(|view| {
        if let Some(view) = view.borrow_mut().as_mut().filter(|view| view.number == number) {
            if let Some(id) = stopped {
                view.stopping.remove(id);
            }
            view.rests = true;
        }
    });
    let_go_when_idle();
}

/// The page of the view `number` was given long enough to say its last
/// machine has stopped: when it still runs none, it is let go of now,
/// whatever still waits for it (which is answered as for a page with no
/// machine).
fn given_up(number: u64) {
    let idle = VIEW.with(|view| view.borrow().as_ref().is_some_and(|view| view.number == number && view.machines.is_empty()));
    if idle {
        VIEW.with(|view| drop(view.borrow_mut().take()));
        super::let_go(&super::in_the_app());
    }
}

/// Let go of the view when it rests, runs no machine, none of its
/// machines is stopping still, and nothing asked
/// of its page still waits for an answer: the system then ends the page's
/// process. (An ask that waits is answered first: it may be one told a
/// moment ago, on another thread, that this page has yet to be given.)
fn let_go_when_idle() {
    let page = super::in_the_app();
    let idle = VIEW.with(|view| view.borrow().as_ref().is_some_and(|view| view.rests && view.machines.is_empty() && view.stopping.is_empty())) && !super::kernels::waits(&page);
    if idle {
        VIEW.with(|view| drop(view.borrow_mut().take()));
        // Nothing waited, so nothing is answered for the page: an ask
        // made in this very moment, on another thread, is for the next
        // view, which its call makes.
        super::rested(&page);
    }
}

/// Start a script in the page that never ends. While one runs, WebKit
/// counts the page as at work and leaves its process at the priority of
/// what a person waits for; it ends with the page.
fn keep_awake(web: &WKWebView) {
    let never_ends = ns_string!("await new Promise(() => {})");
    // SAFETY: on the main thread, in the page's own world; nothing is given
    // to the script, and nobody waits for what it gives back.
    unsafe {
        let Some(main) = MainThreadMarker::new() else { return };
        web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(never_ends, None, None, &WKContentWorld::pageWorld(main), None);
    }
}

/// Run one line of script in the page. Nothing comes back here: the page
/// says what came of it in a message.
fn run(web: &WKWebView, script: &str) {
    // SAFETY: on the main thread (the view is only ever reached there),
    // with a text WebKit copies before this returns.
    unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(script), None) };
}

/// Make the view, and start loading the page. `Err` when the kernel's
/// files are not on this Mac, with the sentence that says where they were
/// looked for.
fn make(main: MainThreadMarker) -> Result<View, String> {
    let folder = files::folder()?;
    let (files, messages, watching) = (Files::new(main, folder), Messages::new(main), Watching::new(main));
    // SAFETY: all of it on the main thread, with objects that live at
    // least as long as the calls: the configuration keeps the two it is
    // given, and the view is kept with the third (`View`).
    unsafe {
        let configuration = WKWebViewConfiguration::new(main);
        configuration.setURLSchemeHandler_forURLScheme(Some(ProtocolObject::from_ref(&*files)), &NSString::from_str(files::SCHEME));
        configuration.userContentController().addScriptMessageHandler_name(ProtocolObject::from_ref(&*messages), ns_string!("dry"));
        // In no window, and still not slowed. (Asked only of a system
        // that knows the setting: an older one would stop the app here.)
        let preferences = configuration.preferences();
        if preferences.respondsToSelector(sel!(setInactiveSchedulingPolicy:)) {
            preferences.setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None);
        }
        // (A size is asked for, though nothing is drawn: a view with no
        // size at all may be treated as one that needs no work.)
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(800.0, 600.0));
        let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(main), frame, &configuration);
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*watching)));
        let number = MADE.replace(MADE.get() + 1) + 1;
        let address = files::start(number);
        let start = NSURL::URLWithString(&NSString::from_str(&address)).ok_or_else(|| format!("{address}: not an address the system takes"))?;
        web.loadRequest(&NSURLRequest::requestWithURL(&start));
        // A page that never says it is loaded is given up, so nothing
        // waits for it without end. (`after`: run on the main thread, once
        // the time is up. It is refused only for a time that cannot be.)
        if let Ok(when) = DispatchTime::try_from(LOADS_WITHIN) {
            let _ = DispatchQueue::main().after(when, move || not_loaded_in_time(number));
        }
        Ok(View { number, web, ready: false, waiting: Vec::new(), machines: BTreeSet::new(), stopping: BTreeSet::new(), rests: false, _watching: watching })
    }
}

/// The time a page has to load is up for the view `number`: when it is
/// still the app's view and its page never said it was loaded, it is lost.
fn not_loaded_in_time(number: u64) {
    let waits = VIEW.with(|view| view.borrow().as_ref().is_some_and(|view| view.number == number && !view.ready));
    if waits {
        lost(format!("the app's own page for it did not load within {} seconds", LOADS_WITHIN.as_secs()));
    }
}

/// The page of the view `number` is loaded: what was told meanwhile runs
/// now, in order. One of a view that was let go of since is not listened to.
fn ready(number: u64) {
    VIEW.with(|view| {
        let mut view = view.borrow_mut();
        let Some(view) = view.as_mut().filter(|view| view.number == number) else { return };
        view.ready = true;
        keep_awake(&view.web);
        for script in std::mem::take(&mut view.waiting) {
            run(&view.web, &script);
        }
    });
}

/// The page is gone, and every machine in it: the view is let go of, so
/// the next machine asked for gets a new one, and whoever had a machine
/// there is told.
fn lost(why: String) {
    // Not let go of here: this is called by the view itself, which must
    // outlive its own call. A moment later, and before anything told from
    // now on, since the main thread's queue keeps the order.
    DispatchQueue::main().exec_async(|| VIEW.with(|view| drop(view.borrow_mut().take())));
    super::heard(&super::in_the_app(), Said::Lost(why));
}

/// What an error of the system says, as words.
fn words_of(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

define_class!(
    // SAFETY: `NSObject` asks nothing of a class made from it, and this
    // one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DryKernelFiles"]
    #[ivars = PathBuf]
    /// Answers the page's asks for an address of the app's own scheme,
    /// from the kernel's folder (its one value).
    struct Files;

    unsafe impl NSObjectProtocol for Files {}

    unsafe impl WKURLSchemeHandler for Files {
        /// The page asks for a file. It is answered whole before this
        /// returns, so an ask is never still open when WebKit gives it up.
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _web: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            // SAFETY: called by WebKit on the main thread with a task that
            // is open; each of its four calls is made once, in the order
            // WebKit asks for, and none after `didFinish`.
            unsafe {
                let request = task.request();
                let Some(address) = request.URL() else {
                    return task.didFailWithError(&NSError::new(400, ns_string!("dry.kernel")));
                };
                let method = request.HTTPMethod().map_or_else(|| "GET".to_string(), |method| method.to_string());
                let path = address.path().map(|path| path.to_string()).unwrap_or_default();
                let range = request.valueForHTTPHeaderField(ns_string!("Range")).map(|range| range.to_string());
                let answer = files::answer(self.ivars(), &method, &path, range.as_deref());
                let names: Vec<Retained<NSString>> = answer.headers.iter().map(|(name, _)| NSString::from_str(name)).collect();
                let values: Vec<Retained<NSString>> = answer.headers.iter().map(|(_, value)| NSString::from_str(value)).collect();
                let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
                let headers = NSDictionary::from_retained_objects(&names, &values);
                let Some(response) =
                    NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(NSHTTPURLResponse::alloc(), &address, isize::try_from(answer.status).unwrap_or(500), Some(ns_string!("HTTP/1.1")), Some(&headers))
                else {
                    return task.didFailWithError(&NSError::new(500, ns_string!("dry.kernel")));
                };
                task.didReceiveResponse(&response);
                task.didReceiveData(&NSData::with_bytes(&answer.body));
                task.didFinish();
            }
        }

        /// WebKit gives an ask up. None is open by then (above), so there
        /// is nothing to stop.
        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _web: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

impl Files {
    fn new(main: MainThreadMarker, folder: PathBuf) -> Retained<Files> {
        let this = Files::alloc(main).set_ivars(folder);
        // SAFETY: `NSObject`'s own `init`, on an object just made.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: as for `Files`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DryKernelMessages"]
    /// Takes what the page says: each message is one JSON text.
    struct Messages;

    unsafe impl NSObjectProtocol for Messages {}

    unsafe impl WKScriptMessageHandler for Messages {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn received(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: called by WebKit on the main thread, with a message
            // that lives for the call.
            let body = unsafe { message.body() };
            // (`downcast_ref`: the body as a text, when it is one.)
            let said = match body.downcast_ref::<NSString>() {
                Some(text) => calls::read(&text.to_string()),
                None => Err("a message of the page is not text".to_string()),
            };
            match said {
                Ok(Said::Ready { view }) => ready(view),
                Ok(Said::Stopped { id, view }) => rest(view, Some(&id)),
                Ok(said) => {
                    let answered = matches!(said, Said::Answer { .. });
                    super::heard(&super::in_the_app(), said);
                    // The last thing asked of a page that rests was answered.
                    if answered {
                        let_go_when_idle();
                    }
                }
                Err(problem) => super::say(&problem),
            }
        }
    }
);

impl Messages {
    fn new(main: MainThreadMarker) -> Retained<Messages> {
        let this = Messages::alloc(main).set_ivars(());
        // SAFETY: `NSObject`'s own `init`, on an object just made.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: as for `Files`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DryKernelWatching"]
    /// Hears when the page is lost: it could not be loaded, or the process
    /// the system runs it in ended (it crashed, or was ended for the
    /// memory it took).
    struct Watching;

    unsafe impl NSObjectProtocol for Watching {}

    unsafe impl WKNavigationDelegate for Watching {
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn not_loaded(&self, _web: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            lost(format!("the app's own page for it could not be loaded ({})", words_of(error)));
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn not_shown(&self, _web: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) {
            lost(format!("the app's own page for it could not be loaded ({})", words_of(error)));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn ended(&self, _web: &WKWebView) {
            lost("the process the system ran it in ended".to_string());
        }
    }
);

impl Watching {
    fn new(main: MainThreadMarker) -> Retained<Watching> {
        let this = Watching::alloc(main).set_ivars(());
        // SAFETY: `NSObject`'s own `init`, on an object just made.
        unsafe { msg_send![super(this), init] }
    }
}
