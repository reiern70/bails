//! The names of the DOM's events (#1708), for what takes an event's name, so that a misspelled one does not compile:
//!
//! ```
//! # use bails::{ComponentExt, Container, dom};
//! # struct Counter { clicks: u32 }
//! let count = Container::empty().on(dom::DBLCLICK, |counter: &mut Counter, _cx| counter.clicks += 1);
//! ```
//!
//! They are text, so they go wherever a `&str` does, the tester's `fire` too. An event of the page's own scripts is
//! named by its text, best a constant of the application's.

macro_rules! events {
    ($($constant:ident = $name:literal),+ $(,)?) => {
        $(
            #[doc = concat!("The event `", $name, "`.")]
            pub const $constant: &str = $name;
        )+

        #[cfg(test)]
        const ALL: &[(&str, &str)] = &[$((stringify!($constant), $name)),+];
    };
}

events! {
    ANIMATIONEND = "animationend",
    BEFOREINPUT = "beforeinput",
    BLUR = "blur",
    CANCEL = "cancel",
    CHANGE = "change",
    CLICK = "click",
    CLOSE = "close",
    CONTEXTMENU = "contextmenu",
    COPY = "copy",
    CUT = "cut",
    DBLCLICK = "dblclick",
    DRAGEND = "dragend",
    DRAGENTER = "dragenter",
    DRAGLEAVE = "dragleave",
    DRAGOVER = "dragover",
    DRAGSTART = "dragstart",
    DROP = "drop",
    ENDED = "ended",
    ERROR = "error",
    FOCUS = "focus",
    FOCUSIN = "focusin",
    FOCUSOUT = "focusout",
    INPUT = "input",
    INVALID = "invalid",
    KEYDOWN = "keydown",
    KEYUP = "keyup",
    LOAD = "load",
    MOUSEDOWN = "mousedown",
    MOUSEENTER = "mouseenter",
    MOUSELEAVE = "mouseleave",
    MOUSEMOVE = "mousemove",
    MOUSEOUT = "mouseout",
    MOUSEOVER = "mouseover",
    MOUSEUP = "mouseup",
    PASTE = "paste",
    PAUSE = "pause",
    PLAY = "play",
    POINTERCANCEL = "pointercancel",
    POINTERDOWN = "pointerdown",
    POINTERENTER = "pointerenter",
    POINTERLEAVE = "pointerleave",
    POINTERMOVE = "pointermove",
    POINTERUP = "pointerup",
    RESET = "reset",
    RESIZE = "resize",
    SCROLL = "scroll",
    SCROLLEND = "scrollend",
    SELECT = "select",
    SUBMIT = "submit",
    TOGGLE = "toggle",
    TOUCHCANCEL = "touchcancel",
    TOUCHEND = "touchend",
    TOUCHMOVE = "touchmove",
    TOUCHSTART = "touchstart",
    TRANSITIONEND = "transitionend",
    WHEEL = "wheel",
}

#[cfg(test)]
mod tests {
    use super::ALL;

    #[test]
    fn each_constant_is_named_after_its_event() {
        for (constant, name) in ALL {
            assert_eq!(constant.to_ascii_lowercase(), *name);
        }
    }
}
