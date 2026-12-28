//! How many words come out wrong when whole texts are typed, to compare before and after a change:
//!
//! cargo run --release -p gorush-app --example typing_rate -- <folder with texts> [how many to list]
//!
//! Unpack these into the folder, under the names given. Files that are missing are skipped.
//!
//! - ted-vi.txt: https://object.pouta.csc.fi/OPUS-TED2020/v1/mono/vi.txt.gz
//! - ted-en.txt: https://object.pouta.csc.fi/OPUS-TED2020/v1/mono/en.txt.gz
//! - vie.tsv: https://downloads.tatoeba.org/exports/per_language/vie/vie_sentences.tsv.bz2
//! - eng.tsv: https://downloads.tatoeba.org/exports/per_language/eng/eng_sentences.tsv.bz2
//!
//! The dictionaries are counted from Tatoeba, so only TED tells how well other texts do: keep it out
//! of them.

use std::collections::HashMap;
use std::path::Path;

use gorush_app::{keys, KeyPress, Method, Modifiers, Reaction, Session, Settings};

#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// "tieengs"
    ToneLast,
    /// "tieesng"
    ToneAtVowel,
    /// "tienges"
    AllLast,
}

const STYLES: [Style; 3] = [Style::ToneLast, Style::ToneAtVowel, Style::AllLast];

/// The letter without marks, its mark (as Telex types it) and its tone (0 for none)
fn split(c: char) -> Option<(char, char, usize)> {
    const LETTERS: [(&str, char, char); 12] = [
        ("aáàảãạ", 'a', ' '),
        ("ăắằẳẵặ", 'a', 'w'),
        ("âấầẩẫậ", 'a', 'a'),
        ("eéèẻẽẹ", 'e', ' '),
        ("êếềểễệ", 'e', 'e'),
        ("iíìỉĩị", 'i', ' '),
        ("oóòỏõọ", 'o', ' '),
        ("ôốồổỗộ", 'o', 'o'),
        ("ơớờởỡợ", 'o', 'w'),
        ("uúùủũụ", 'u', ' '),
        ("ưứừửữự", 'u', 'w'),
        ("yýỳỷỹỵ", 'y', ' '),
    ];
    if c == 'đ' {
        return Some(('d', 'd', 0));
    }
    for (letters, plain, mark) in LETTERS {
        if let Some(tone) = letters.chars().position(|letter| letter == c) {
            return Some((plain, mark, tone));
        }
    }
    c.is_ascii_lowercase().then_some((c, ' ', 0))
}

fn keys_of(word: &str, method: Method, style: Style) -> Option<String> {
    let letters: Vec<_> = word
        .to_lowercase()
        .chars()
        .map(split)
        .collect::<Option<_>>()?;
    let tone_key = |tone: usize| {
        let keys = if method == Method::Telex {
            "sfrxj"
        } else {
            "12345"
        };
        tone.checked_sub(1)
            .and_then(|index| keys.chars().nth(index))
    };
    let (mut typed, mut marks, mut last_tone) = (String::new(), String::new(), None);
    for (index, &(plain, mark, tone)) in letters.iter().enumerate() {
        typed.push(plain);
        // One key marks both letters of "ươ"
        let shared =
            plain == 'u' && mark == 'w' && matches!(letters.get(index + 1), Some(('o', 'w', _)));
        if mark != ' ' && !shared {
            let key = match (method, plain, mark) {
                (Method::Telex, ..) => mark,
                (_, 'd', _) => '9',
                (_, 'a', 'w') => '8',
                (_, _, 'w') => '7',
                _ => '6',
            };
            if style != Style::AllLast {
                typed.push(key);
            } else if !marks.contains(key) {
                marks.push(key);
            }
        }
        if style == Style::ToneAtVowel {
            typed.extend(tone_key(tone));
        } else {
            last_tone = last_tone.or(tone_key(tone));
        }
    }
    typed.push_str(&marks);
    typed.extend(last_tone);
    if word.starts_with(char::is_uppercase) {
        typed[..1].make_ascii_uppercase();
    }
    Some(typed)
}

fn key_of(c: char) -> Option<(u16, bool)> {
    let lower = c.to_ascii_lowercase();
    if lower.is_ascii_alphanumeric() || c == ' ' {
        return Some((lower as u16, c.is_ascii_uppercase()));
    }
    (0..128)
        .flat_map(|key| [(key, false), (key, true)])
        .find(|&(key, shift)| keys::char_of(key, shift) == Some(c))
}

/// `None` when a character has no key
fn type_all(session: &mut Session, input: &str, screen: &mut String) -> Option<()> {
    for c in input.chars() {
        let (key, shift) = key_of(c)?;
        let press = KeyPress {
            key: Some(key),
            mods: Modifiers {
                shift,
                ..Modifiers::default()
            },
            caps_lock: false,
        };
        match session.key_down(press) {
            Reaction::Pass => screen.push(c),
            Reaction::Replace {
                backspaces,
                text,
                resend_key,
            } => {
                for _ in 0..backspaces {
                    screen.pop();
                }
                screen.extend(text);
                screen.extend(resend_key.then_some(c));
            }
            Reaction::Toggle => {}
        }
    }
    Some(())
}

/// Words, and what is between them
fn pieces(text: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let mut in_word = None;
    for (at, c) in text.char_indices() {
        if in_word.is_some_and(|before| before != c.is_alphabetic()) {
            pieces.push(&text[start..at]);
            start = at;
        }
        in_word = Some(c.is_alphabetic());
    }
    pieces.push(&text[start..]);
    pieces
}

fn words(text: &str) -> Vec<String> {
    let is_word = |piece: &&str| piece.starts_with(char::is_alphabetic);
    let pieces = pieces(text).into_iter().filter(is_word);
    pieces.map(str::to_lowercase).collect()
}

/// Same letters, marks and tone, wherever the tone stands: "hoà" and "hòa"
fn same(a: &str, b: &str) -> bool {
    let sorted = |word: &str| {
        let parts: Vec<_> = word
            .chars()
            .map(|c| split(c).unwrap_or((c, ' ', 0)))
            .collect();
        let letters: Vec<_> = parts.iter().map(|part| (part.0, part.1)).collect();
        let tone = parts.iter().map(|part| part.2).max();
        (letters, tone)
    };
    sorted(a) == sorted(b)
}

#[derive(Default)]
struct Tally {
    words: usize,
    wrong: HashMap<(String, String), usize>,
}

impl Tally {
    fn show(&self, name: &str, listed: usize) {
        let wrong: usize = self.wrong.values().sum();
        let percent = wrong as f64 * 100.0 / self.words.max(1) as f64;
        println!(
            "{name}: {} words, {wrong} wrong ({percent:.3}%)",
            self.words
        );
        let mut list: Vec<_> = self.wrong.iter().collect();
        list.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let list: Vec<_> = list
            .into_iter()
            .take(listed)
            .map(|((meant, typed), count)| format!("{meant}>{typed}:{count}"))
            .collect();
        if !list.is_empty() {
            println!("    {}", list.join(" "));
        }
    }
}

fn type_texts<'a>(texts: impl Iterator<Item = &'a str>, method: Method, style: Style) -> Tally {
    let mut tally = Tally::default();
    for text in texts {
        let text = text
            .replace(['’', '‘'], "'")
            .replace(['“', '”'], "\"")
            .replace(['–', '—'], "-")
            .replace('…', "...")
            + " ";
        let input: Option<String> = pieces(&text)
            .into_iter()
            .map(|piece| {
                if piece.starts_with(char::is_alphabetic) {
                    keys_of(piece, method, style)
                } else {
                    Some(piece.to_owned())
                }
            })
            .collect();
        let mut session = Session::new(Settings {
            method,
            ..Settings::default()
        });
        let mut screen = String::new();
        // Other alphabets and symbols can't be typed at all
        let Some(()) = input.and_then(|input| type_all(&mut session, &input, &mut screen)) else {
            continue;
        };
        let (meant, typed) = (words(&text), words(&screen));
        if meant.len() != typed.len() {
            continue;
        }
        tally.words += meant.len();
        for (meant, typed) in meant.into_iter().zip(typed) {
            if !same(&meant, &typed) {
                *tally.wrong.entry((meant, typed)).or_default() += 1;
            }
        }
    }
    tally
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().expect("the folder with texts");
    let listed = arguments
        .next()
        .map_or(20, |n| n.parse().expect("a number"));

    let known = |file: &'static str, least: u32| {
        file.lines()
            .filter_map(|line| line.split_once(' '))
            .filter(move |(_, count)| count.parse::<u32>().is_ok_and(|count| count >= least))
            .map(|(word, _)| word)
    };
    let vietnamese = include_str!("../../engine/data/vi.txt");
    for style in STYLES {
        let tally = type_texts(known(vietnamese, 1), Method::Telex, style);
        tally.show("Vietnamese words, Telex", listed);
    }
    type_texts(known(vietnamese, 1), Method::Vni, Style::ToneLast)
        .show("Vietnamese words, VNI", listed);
    let english = include_str!("../../engine/data/en.txt");
    type_texts(known(english, 5), Method::Telex, Style::ToneLast).show("English words", listed);

    // The name, every how many lines, and whether it is worth typing in every style
    for (name, step, vietnamese) in [
        ("ted-vi.txt", 2, true),
        ("ted-en.txt", 12, false),
        ("vie.tsv", 1, true),
        ("eng.tsv", 40, false),
        ("mixed.txt", 1, true),
    ] {
        let Ok(file) = std::fs::read_to_string(Path::new(&folder).join(name)) else {
            println!("{name}: not there");
            continue;
        };
        let texts: Vec<_> = file
            .lines()
            .step_by(step)
            .filter_map(|line| line.rsplit('\t').next())
            .filter(|text| text.len() < 400)
            .collect();
        for style in STYLES.into_iter().take(if vietnamese { 3 } else { 1 }) {
            let tally = type_texts(texts.iter().copied(), Method::Telex, style);
            tally.show(name, listed);
        }
    }
}
