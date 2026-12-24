//! A quit on macOS, heard before it happens.
//!
//! Cmd-Q, the menu, the Dock and another program all end the app in one way. macOS
//! asks the app's delegate whether it may (`applicationShouldTerminate:`), and it
//! asks the same at a log out, a restart and a shut down. The delegate that Tauri
//! brings has no answer to that. macOS takes this for a yes, and Tauri says that the
//! app ends when it already does. So the delegate is given an answer here.
//!
//! What the system asks for is never held up: a log out waits for each app, and it is
//! given up when one says no.

use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, class, ffi, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};

/// Whether the app may end now, for a person who quits.
static MAY_QUIT: OnceLock<Box<dyn Fn() -> bool + Send + Sync>> = OnceLock::new();

/// Have macOS ask `may_quit`, on the main thread, before the app ends because the
/// person wants it to. When that is false the app goes on. For the main thread, once
/// the app has its delegate.
///
/// # Errors
///
/// When the delegate cannot be given an answer. A quit then ends the app as if
/// nobody had asked.
pub fn ask_first(may_quit: impl Fn() -> bool + Send + Sync + 'static) -> Result<(), String> {
    let _ = MAY_QUIT.set(Box::new(may_quit));
    let given = MainThreadMarker::new()
        .and_then(|main| NSApplication::sharedApplication(main).delegate())
        .is_some_and(|delegate| {
            let delegate: &AnyObject = delegate.as_ref();
            answers(delegate.class())
        });
    let refused = || "macOS does not ask this app before it quits".to_owned();
    given.then_some(()).ok_or_else(refused)
}

/// Give the objects of `class` the answer. False when they have one of their own.
fn answers(class: &AnyClass) -> bool {
    type Answer =
        extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply;
    // SAFETY: what macOS calls has the signature that it expects for this selector,
    // which the last text says too: a word for the answer, and an object, a selector
    // and an object. The class is a registered one.
    let added = unsafe {
        let answer = std::mem::transmute::<Answer, Imp>(may_terminate);
        let class = std::ptr::from_ref(class).cast_mut();
        let types = c"Q@:@".as_ptr();
        ffi::class_addMethod(class, sel!(applicationShouldTerminate:), answer, types)
    };
    added.as_bool()
}

/// The delegate's answer.
extern "C-unwind" fn may_terminate(
    _delegate: &AnyObject,
    _: Sel,
    _app: *mut AnyObject,
) -> NSApplicationTerminateReply {
    let may = system_asks() || MAY_QUIT.get().is_none_or(|may_quit| may_quit());
    if may {
        NSApplicationTerminateReply::TerminateNow
    } else {
        NSApplicationTerminateReply::TerminateCancel
    }
}

/// Whether the quit that is under way is the system's, for a log out, a restart or a
/// shut down.
fn system_asks() -> bool {
    // SAFETY: a class of Foundation's, and two of its methods that take nothing and
    // give an object, the second one or none.
    let event: Option<Retained<AnyObject>> = unsafe {
        let events: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        msg_send![&events, currentAppleEvent]
    };
    event.is_some_and(|event| gives_a_reason(&event))
}

/// Whether `event`, which asks an app to quit, says why. Only the system's does
/// (`kAEQuitReason` in Apple's `AERegistry.h`).
fn gives_a_reason(event: &AnyObject) -> bool {
    const WHY: u32 = u32::from_be_bytes(*b"why?");
    // SAFETY: `event` is an `NSAppleEventDescriptor`. Both methods take a keyword of
    // four bytes, and give a descriptor or none.
    let [attribute, parameter]: [Option<Retained<AnyObject>>; 2] = unsafe {
        [
            msg_send![event, attributeDescriptorForKeyword: WHY],
            msg_send![event, paramDescriptorForKeyword: WHY],
        ]
    };
    attribute.is_some() || parameter.is_some()
}

#[cfg(test)]
mod tests {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, ClassBuilder};
    use objc2::{class, msg_send, sel};
    use objc2_app_kit::NSApplicationTerminateReply;

    use super::{MAY_QUIT, answers, gives_a_reason};

    fn four(code: [u8; 4]) -> u32 {
        u32::from_be_bytes(code)
    }

    /// The event that asks this app to quit.
    fn quit_event() -> Retained<AnyObject> {
        // SAFETY: the two methods of Foundation's as its header has them.
        unsafe {
            let here: Retained<AnyObject> =
                msg_send![class!(NSAppleEventDescriptor), currentProcessDescriptor];
            msg_send![
                class!(NSAppleEventDescriptor),
                appleEventWithEventClass: four(*b"aevt"),
                eventID: four(*b"quit"),
                targetDescriptor: &*here,
                returnID: -1_i16,
                transactionID: 0_i32,
            ]
        }
    }

    /// A log out says why it asks, in the place where Apple's header has it or where
    /// the system puts it. Cmd-Q comes with no event, and the Dock's gives no reason.
    #[test]
    fn a_quit_is_the_systems_when_its_event_gives_a_reason() {
        assert!(!gives_a_reason(&quit_event()));
        for why in [*b"rlgo", *b"rest", *b"shut"] {
            // SAFETY: as above.
            unsafe {
                let why: Retained<AnyObject> =
                    msg_send![class!(NSAppleEventDescriptor), descriptorWithTypeCode: four(why)];
                let event = quit_event();
                let keyword = four(*b"why?");
                let () = msg_send![&event, setAttributeDescriptor: &*why, forKeyword: keyword];
                assert!(gives_a_reason(&event));
                let event = quit_event();
                let () = msg_send![&event, setParamDescriptor: &*why, forKeyword: keyword];
                assert!(gives_a_reason(&event));
            }
        }
    }

    /// The delegate says what the shell says. One that has an answer keeps it.
    #[test]
    fn the_delegate_is_given_an_answer() {
        let class = ClassBuilder::new(c"ExerciseTestDelegate", class!(NSObject)).expect("new");
        let class = class.register();
        assert!(answers(class));
        assert!(!answers(class), "it has one");
        // SAFETY: a new object of that class, and the method that it was just given.
        let asked = || unsafe {
            let delegate: Retained<AnyObject> = msg_send![class, new];
            let has: bool =
                msg_send![&delegate, respondsToSelector: sel!(applicationShouldTerminate:)];
            assert!(has);
            let nobody: Option<&AnyObject> = None;
            let answer: NSApplicationTerminateReply =
                msg_send![&delegate, applicationShouldTerminate: nobody];
            answer
        };
        assert_eq!(asked(), NSApplicationTerminateReply::TerminateNow);
        assert!(MAY_QUIT.set(Box::new(|| false)).is_ok());
        assert_eq!(asked(), NSApplicationTerminateReply::TerminateCancel);
    }
}
