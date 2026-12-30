//! Types the engine's output into the focused app.
//!
//! Most apps take a whole replacement in one burst, sent from the hook. Slower ones are served by
//! a worker thread. While that is [`busy`], the hook swallows the user's keys and queues them here
//! with [`replay`], so the app still gets everything in the order it was typed.

use std::cell::RefCell;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::{sleep, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{KBDLLHOOKSTRUCT, LLKHF_EXTENDED};

use crate::apps::{Completes, Pace, Style};
use crate::{browser, keymap};

/// Marks our own events so the hook lets them through ("GRSH")
pub const TAG: usize = 0x4752_5348;

/// A narrow no-break space: address bars don't complete anything after it
const PLACEHOLDER: char = '\u{202F}';

/// Of Backspace: remote desktops pass on scan codes, not virtual keys
const SCAN_BACK: u16 = 0x0E;

/// Jobs queued or being sent
static PENDING: AtomicUsize = AtomicUsize::new(0);
/// Caps Lock presses queued: the system's Caps Lock state doesn't include them yet
static PENDING_CAPS: AtomicUsize = AtomicUsize::new(0);
/// Changes when another window gets the focus; jobs from before are not for it
static FOCUS: AtomicU32 = AtomicU32::new(0);
/// Changes whenever another field, even in the same window, may have got the focus
static FIELD: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static WORKER: RefCell<Option<(Sender<Job>, JoinHandle<()>)>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
struct Key {
    vk: u16,
    scan: u16,
    flags: u32,
}

impl Key {
    fn new(key: &KBDLLHOOKSTRUCT, down: bool) -> Self {
        let extended = key.flags & LLKHF_EXTENDED != 0;
        Self {
            vk: key.vkCode as u16,
            scan: key.scanCode as u16,
            flags: if extended { KEYEVENTF_EXTENDEDKEY } else { 0 }
                | if down { 0 } else { KEYEVENTF_KEYUP },
        }
    }

    fn is_down(self) -> bool {
        self.flags & KEYEVENTF_KEYUP == 0
    }

    fn input(self) -> INPUT {
        event(self.vk, self.scan, self.flags)
    }
}

enum Work {
    Replace {
        style: Style,
        backspaces: u8,
        text: Vec<char>,
    },
    Key(Key),
}

struct Job {
    work: Work,
    focus: u32,
    field: u32,
}

pub fn busy() -> bool {
    PENDING.load(SeqCst) > 0
}

/// The Caps Lock state is about to flip
pub fn caps_flip_pending() -> bool {
    PENDING_CAPS.load(SeqCst) % 2 == 1
}

/// The focus moved: drop what was meant for the previous window
pub fn focus_moved() {
    FOCUS.fetch_add(1, SeqCst);
}

/// A click, Tab, Ctrl+L...
pub fn field_may_have_changed() {
    FIELD.fetch_add(1, SeqCst);
}

/// `resend`: a swallowed key press to send after the text
pub fn replace(style: Style, backspaces: u8, text: Vec<char>, resend: Option<&KBDLLHOOKSTRUCT>) {
    // Key down only: the user's own key-up follows
    let resend = resend.map(|key| Key::new(key, true));
    if style.pace.is_burst() && !busy() {
        // Nothing the user types can land in the middle
        send(&burst(backspaces, &text, resend));
        return;
    }
    enqueue(Work::Replace {
        style,
        backspaces,
        text,
    });
    if let Some(key) = resend {
        enqueue(Work::Key(key));
    }
}

/// Alt pressed and released with nothing in between opens the app's menu. After a swallowed Alt+Z
/// that is what the app would see, so give it a key that means nothing.
pub fn keep_menu_closed() {
    const UNASSIGNED: u16 = 0xE8;
    send(&[
        event(UNASSIGNED, 0, 0),
        event(UNASSIGNED, 0, KEYEVENTF_KEYUP),
    ]);
}

pub fn replay(key: &KBDLLHOOKSTRUCT, down: bool) {
    enqueue(Work::Key(Key::new(key, down)));
}

/// Sends what is still queued, so no key stays held down. Only after the hooks are gone: they run
/// on this thread, and every key sent would wait for them.
pub fn finish() {
    if let Some((queue, worker)) = WORKER.take() {
        drop(queue);
        let _ = worker.join();
    }
}

fn enqueue(work: Work) {
    PENDING.fetch_add(1, SeqCst);
    if is_caps_press(&work) {
        PENDING_CAPS.fetch_add(1, SeqCst);
    }
    let job = Job {
        work,
        focus: FOCUS.load(SeqCst),
        field: FIELD.load(SeqCst),
    };
    WORKER.with_borrow_mut(|worker| {
        let (queue, _) = worker.get_or_insert_with(|| {
            let (queue, jobs) = channel();
            (queue, std::thread::spawn(|| serve(jobs)))
        });
        queue.send(job).expect("the worker runs until `finish`");
    });
}

fn is_caps_press(work: &Work) -> bool {
    matches!(work, Work::Key(key) if key.vk == VK_CAPITAL && key.is_down())
}

fn serve(jobs: Receiver<Job>) {
    for job in jobs {
        run(&job);
        if is_caps_press(&job.work) {
            PENDING_CAPS.fetch_sub(1, SeqCst);
        }
        PENDING.fetch_sub(1, SeqCst);
    }
}

fn run(job: &Job) {
    let current = || FOCUS.load(SeqCst) == job.focus;
    match &job.work {
        Work::Key(key) => {
            // Releases and modifiers always go through, or the key would stay held down
            if current() || !key.is_down() || keymap::is_state_key(key.vk) {
                send(&[key.input()]);
            }
        }
        Work::Replace {
            style,
            backspaces,
            text,
        } => {
            // Stops at the first `None`, once the focus has moved
            let step = |inputs: &[INPUT], wait: Duration| {
                current().then(|| {
                    send(inputs);
                    pause(wait);
                })
            };
            let completes = || match style.completes {
                Completes::Nowhere => false,
                Completes::OutsidePages => !browser::focus_in_page(job.field),
                Completes::Everywhere => true,
            };
            let _ = replace_slowly(style.pace, *backspaces, text, completes, step);
        }
    }
}

/// `completes` can be slow to find out, so it is only asked when needed. In such a field, typing a
/// character replaces the selected completion, and one more Backspace removes that character. In a
/// page a full field would refuse the character, and the extra Backspace delete a letter.
fn replace_slowly(
    pace: Pace,
    backspaces: u8,
    text: &[char],
    completes: impl Fn() -> bool,
    step: impl Fn(&[INPUT], Duration) -> Option<()>,
) -> Option<()> {
    let Pace {
        backspace,
        before_text,
        character,
    } = pace;
    if backspaces > 0 {
        let drop_completion = completes();
        if drop_completion {
            step(&burst(0, &[PLACEHOLDER], None), backspace)?;
        }
        for _ in 0..backspaces as usize + drop_completion as usize {
            step(&burst(1, &[], None), backspace)?;
        }
        pause(before_text);
    }
    for &c in text {
        step(&burst(0, &[c], None), character)?;
    }
    Some(())
}

fn pause(time: Duration) {
    if !time.is_zero() {
        sleep(time);
    }
}

fn event(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}

fn burst(backspaces: u8, text: &[char], resend: Option<Key>) -> Vec<INPUT> {
    let mut inputs = Vec::with_capacity(2 * (backspaces as usize + text.len()) + 1);
    for _ in 0..backspaces {
        inputs.push(event(VK_BACK, SCAN_BACK, 0));
        inputs.push(event(VK_BACK, SCAN_BACK, KEYEVENTF_KEYUP));
    }
    for c in text {
        for &unit in c.encode_utf16(&mut [0; 2]).iter() {
            inputs.push(event(0, unit, KEYEVENTF_UNICODE));
            inputs.push(event(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
    inputs.extend(resend.map(Key::input));
    inputs
}

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        // SAFETY: the pointer and count describe `inputs`, which outlives the call
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                size_of::<INPUT>() as i32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn keys(inputs: &[INPUT]) -> Vec<(u16, u16, bool)> {
        inputs
            .iter()
            // SAFETY: `event` always fills the keyboard member
            .map(|i| unsafe { i.Anonymous.ki })
            .map(|k| (k.wVk, k.wScan, k.dwFlags & KEYEVENTF_KEYUP != 0))
            .collect()
    }

    #[test]
    fn erases_then_types_then_resends() {
        let comma = Key {
            vk: VK_OEM_COMMA,
            scan: 0x33,
            flags: 0,
        };
        assert_eq!(
            keys(&burst(1, &['ế', '😀'], Some(comma))),
            [
                (VK_BACK, SCAN_BACK, false),
                (VK_BACK, SCAN_BACK, true),
                (0, 'ế' as u16, false),
                (0, 'ế' as u16, true),
                (0, 0xD83D, false),
                (0, 0xD83D, true),
                (0, 0xDE00, false),
                (0, 0xDE00, true),
                (VK_OEM_COMMA, 0x33, false),
            ]
        );
    }

    /// The keys pressed, one entry per step; stops as if the focus moved after `limit` steps
    fn steps(completes: bool, limit: usize) -> Vec<(u16, u16)> {
        let sent = RefCell::new(Vec::new());
        let _ = replace_slowly(
            Pace::default(),
            2,
            &['ệ', 't'],
            || completes,
            |inputs, _| {
                let mut sent = sent.borrow_mut();
                (sent.len() < limit).then(|| {
                    let (vk, scan, _) = keys(inputs)[0];
                    sent.push((vk, scan));
                })
            },
        );
        sent.into_inner()
    }

    #[test]
    fn slow_apps_get_one_character_at_a_time() {
        let back = (VK_BACK, SCAN_BACK);
        let typed = |c: char| (0, c as u16);
        assert_eq!(steps(false, 99), [back, back, typed('ệ'), typed('t')]);
        assert_eq!(
            steps(true, 99),
            [typed(PLACEHOLDER), back, back, back, typed('ệ'), typed('t')]
        );
    }

    #[test]
    fn stops_when_the_focus_moves() {
        assert_eq!(steps(false, 1), [(VK_BACK, SCAN_BACK)]);
    }
}
