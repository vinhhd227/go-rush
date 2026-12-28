//! Types the engine's output into the focused app.
//!
//! All of it is sent from the event tap while that holds the user's key: what they type next waits
//! behind the tap, so nothing can overtake. That also allows short waits for slow apps.

use std::cell::OnceCell;
use std::time::Duration;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::*;

use crate::focus::{Pace, Style};

/// Marks our own events so the tap lets them through ("GRSH")
pub const TAG: i64 = 0x4752_5348;

/// A narrow no-break space: address bars don't complete anything after it
const PLACEHOLDER: char = '\u{202F}';
const BACKSPACE: CGKeyCode = 51;
/// How much text one key event can carry, in UTF-16 units
const MOST_UNITS: usize = 20;
/// macOS turns off a tap that holds a key for about a second
const LONGEST_WAIT: Duration = Duration::from_millis(400);

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Backspace,
    Text(Vec<u16>),
    Wait(Duration),
}

/// In an address bar, typing a character replaces the selected completion, and one more Backspace
/// removes that character. Without it the first Backspace would only remove the completion:
/// "tungf" gives "tuùng".
fn plan(pace: Pace, address_bar: bool, backspaces: u8, text: &[char]) -> Vec<Step> {
    let mut steps = Vec::new();
    if backspaces > 0 {
        let drop_completion = address_bar;
        if drop_completion {
            steps.push(Step::Text(units(&[PLACEHOLDER])));
            steps.push(Step::Wait(pace.backspace));
        }
        for _ in 0..backspaces as usize + drop_completion as usize {
            steps.push(Step::Backspace);
            steps.push(Step::Wait(pace.backspace));
        }
        steps.push(Step::Wait(pace.before_text));
    }
    let mut chunk: Vec<u16> = Vec::new();
    for c in text {
        if chunk.len() + c.len_utf16() > MOST_UNITS {
            steps.push(Step::Text(std::mem::take(&mut chunk)));
            steps.push(Step::Wait(pace.text));
        }
        chunk.extend(units(&[*c]));
    }
    if !chunk.is_empty() {
        steps.push(Step::Text(chunk));
        steps.push(Step::Wait(pace.text));
    }
    steps.retain(|step| *step != Step::Wait(Duration::ZERO));
    steps
}

fn units(text: &[char]) -> Vec<u16> {
    text.iter().collect::<String>().encode_utf16().collect()
}

/// `proxy` must be that of the tap being called. What is sent comes before the event the tap
/// returns.
pub unsafe fn replace(proxy: CGEventTapProxy, style: Style, backspaces: u8, text: &[char]) {
    let mut waited = Duration::ZERO;
    for step in plan(style.pace, style.address_bar, backspaces, text) {
        match step {
            Step::Backspace => post(proxy, BACKSPACE, &[]),
            Step::Text(units) => post(proxy, 0, &units),
            Step::Wait(time) if waited + time <= LONGEST_WAIT => {
                std::thread::sleep(time);
                waited += time;
            }
            Step::Wait(_) => {}
        }
    }
}

thread_local! {
    /// Of its own, so that the modifiers the user holds are not added to what is sent
    static SOURCE: OnceCell<Option<CFRetained<CGEventSource>>> = const { OnceCell::new() };
}

/// A key pressed and released, typing `text` if there is any
unsafe fn post(proxy: CGEventTapProxy, key: CGKeyCode, text: &[u16]) {
    SOURCE.with(|source| {
        let source = source.get_or_init(|| CGEventSource::new(CGEventSourceStateID::Private));
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source.as_deref(), key, down);
            let event = event.as_deref();
            CGEvent::set_flags(event, CGEventFlags(0));
            CGEvent::set_integer_value_field(event, CGEventField::EventSourceUserData, TAG);
            if !text.is_empty() {
                // SAFETY: the length is that of the text
                unsafe {
                    CGEvent::keyboard_set_unicode_string(event, text.len() as _, text.as_ptr())
                };
            }
            // SAFETY: up to the caller
            unsafe { CGEvent::tap_post_event(proxy, event) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(string: &str) -> Step {
        Step::Text(string.encode_utf16().collect())
    }

    #[test]
    fn erases_then_types() {
        let steps = plan(Pace::default(), false, 2, &['ế', 't']);
        assert_eq!(steps, [Step::Backspace, Step::Backspace, text("ết")]);
        assert_eq!(plan(Pace::default(), true, 0, &['a']), [text("a")]);
    }

    #[test]
    fn a_completion_is_dropped_first() {
        let steps = plan(Pace::default(), true, 1, &['ù']);
        assert_eq!(
            steps,
            [
                text("\u{202F}"),
                Step::Backspace,
                Step::Backspace,
                text("ù")
            ]
        );
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let long: Vec<char> = "a".repeat(19).chars().chain(['😀', 'b']).collect();
        let steps = plan(Pace::default(), false, 0, &long);
        assert_eq!(steps, [text(&"a".repeat(19)), text("😀b")]);
    }

    #[test]
    fn slow_apps_get_time() {
        let millis = Duration::from_millis;
        let pace = Pace {
            backspace: millis(1),
            before_text: millis(2),
            text: millis(3),
        };
        assert_eq!(
            plan(pace, false, 1, &['a']),
            [
                Step::Backspace,
                Step::Wait(millis(1)),
                Step::Wait(millis(2)),
                text("a"),
                Step::Wait(millis(3)),
            ]
        );
    }
}
