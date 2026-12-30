//! Types the engine's output into the focused app.
//!
//! All of it is sent from the event tap while that holds the user's key: what they type next waits
//! behind the tap, so nothing can overtake. That also allows short waits for slow apps.

use std::cell::OnceCell;
use std::time::Duration;

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::*;

use crate::focus::{Completion, Style};

/// Marks our own events so the tap lets them through ("GRSH")
pub const TAG: i64 = 0x4752_5348;

/// A narrow no-break space: address bars don't complete anything after it
const PLACEHOLDER: char = '\u{202F}';
const BACKSPACE: CGKeyCode = 51;
const DELETE: CGKeyCode = 117;
const LEFT: CGKeyCode = 123;
/// The keyboard marks its arrows as function and keypad keys
const SHIFT_ARROW: CGEventFlags = CGEventFlags(
    CGEventFlags::MaskShift.0 | CGEventFlags::MaskSecondaryFn.0 | CGEventFlags::MaskNumericPad.0,
);
/// How much text one key event can carry, in UTF-16 units. Some apps only read its first character:
/// Illustrator, TeXstudio, Google Docs in Safari.
const MOST_UNITS: usize = 20;
/// macOS turns off a tap that holds a key for about a second
const LONGEST_WAIT: Duration = Duration::from_millis(400);

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Backspace,
    /// Forward
    Delete,
    /// Shift+Left
    SelectLeft,
    Text(Vec<u16>),
    Wait(Duration),
}

/// In an address bar, typing a character replaces the selected completion, and one more Backspace
/// removes that character. Without it the first Backspace would only remove the completion:
/// "tungf" gives "tuùng".
///
/// Typing over a selection needs no Backspace that a completion could take. Spotlight needs both: it
/// completes again as soon as the character is gone.
fn plan(style: Style, backspaces: u8, text: &[char]) -> Vec<Step> {
    let pace = style.pace;
    let mut steps = Vec::new();
    let mut erased = backspaces;
    if backspaces > 0 && style.completion != Completion::None {
        if style.completion == Completion::Delete {
            steps.push(Step::Delete);
        } else {
            steps.push(Step::Text(units(&[PLACEHOLDER])));
            erased = erased.saturating_add(1);
        }
        steps.push(Step::Wait(pace.backspace));
    }
    if backspaces > 0 && style.type_over {
        for _ in 0..erased {
            steps.push(Step::SelectLeft);
            steps.push(Step::Wait(pace.backspace));
        }
        if text.is_empty() {
            steps.push(Step::Backspace);
        }
        steps.push(Step::Wait(pace.before_text));
    } else if backspaces > 0 {
        for _ in 0..erased {
            steps.push(Step::Backspace);
            steps.push(Step::Wait(pace.backspace));
        }
        steps.push(Step::Wait(pace.before_text));
    }
    let mut chunk: Vec<u16> = Vec::new();
    // Typing over is only for Spotlight, which takes it all at once
    let most = if style.type_over { MOST_UNITS } else { 1 };
    for c in text {
        if !chunk.is_empty() && chunk.len() + c.len_utf16() > most {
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
    for step in plan(style, backspaces, text) {
        match step {
            Step::Backspace => post(proxy, BACKSPACE, CGEventFlags(0), &[]),
            Step::Delete => post(proxy, DELETE, CGEventFlags::MaskSecondaryFn, &[]),
            Step::SelectLeft => post(proxy, LEFT, SHIFT_ARROW, &[]),
            Step::Text(units) => post(proxy, 0, CGEventFlags(0), &units),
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
unsafe fn post(proxy: CGEventTapProxy, key: CGKeyCode, flags: CGEventFlags, text: &[u16]) {
    SOURCE.with(|source| {
        let source = source.get_or_init(|| CGEventSource::new(CGEventSourceStateID::Private));
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source.as_deref(), key, down);
            let event = event.as_deref();
            CGEvent::set_flags(event, flags);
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
    use crate::focus::Pace;

    const ADDRESS_BAR: Style = Style {
        pace: Pace {
            backspace: Duration::ZERO,
            before_text: Duration::ZERO,
            text: Duration::ZERO,
        },
        completion: Completion::Placeholder,
        type_over: false,
    };

    fn text(string: &str) -> Step {
        Step::Text(string.encode_utf16().collect())
    }

    #[test]
    fn erases_then_types() {
        let steps = plan(Style::default(), 2, &['ế', 't']);
        assert_eq!(
            steps,
            [Step::Backspace, Step::Backspace, text("ế"), text("t")]
        );
        assert_eq!(plan(ADDRESS_BAR, 0, &['a']), [text("a")]);
    }

    #[test]
    fn a_completion_is_dropped_first() {
        let steps = plan(ADDRESS_BAR, 1, &['ù']);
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
    fn typing_over_erases_nothing_first() {
        let style = Style {
            type_over: true,
            ..Style::default()
        };
        assert_eq!(
            plan(style, 2, &['ế', 't']),
            [Step::SelectLeft, Step::SelectLeft, text("ết")]
        );
        assert_eq!(plan(style, 1, &[]), [Step::SelectLeft, Step::Backspace]);
        assert_eq!(plan(style, 0, &['a']), [text("a")]);

        let spotlight = Style {
            type_over: true,
            ..ADDRESS_BAR
        };
        assert_eq!(
            plan(spotlight, 1, &['ù']),
            [
                text("\u{202F}"),
                Step::SelectLeft,
                Step::SelectLeft,
                text("ù")
            ]
        );
        let older = Style {
            completion: Completion::Delete,
            ..spotlight
        };
        assert_eq!(
            plan(older, 1, &['ù']),
            [Step::Delete, Step::SelectLeft, text("ù")]
        );
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let long: Vec<char> = "a".repeat(19).chars().chain(['😀', 'b']).collect();
        let style = Style {
            type_over: true,
            ..Style::default()
        };
        assert_eq!(plan(style, 0, &long), [text(&"a".repeat(19)), text("😀b")]);
        assert_eq!(
            plan(Style::default(), 0, &['😀', 'b']),
            [text("😀"), text("b")]
        );
    }

    #[test]
    fn slow_apps_get_time() {
        let millis = Duration::from_millis;
        let pace = Pace {
            backspace: millis(1),
            before_text: millis(2),
            text: millis(3),
        };
        let style = Style {
            pace,
            ..Style::default()
        };
        assert_eq!(
            plan(style, 1, &['a']),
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
