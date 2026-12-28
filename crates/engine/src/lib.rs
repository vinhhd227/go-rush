//! What happens around a word: bamboo-core composes it, this decides at its end whether it was
//! Vietnamese at all, expands shortcuts, and opens it again after Backspace.

mod context;
mod words;

use bamboo_core::{BracketMode, Config, Engine as Bamboo, InputMethod, Mode, ToneStyle, W2uMode};
use context::Context;

pub enum Key {
    /// Any key that types something, the space included
    Char(char),
    Backspace,
    Esc,
    Enter,
}

/// Erase this much and type this instead of the key, or before it
#[derive(Debug, PartialEq, Eq)]
pub struct Edit {
    pub erase: usize,
    pub text: Vec<char>,
    pub then_key: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub vietnamese: bool,
    pub vni: bool,
    pub w_types_u_horn: bool,
    pub brackets_type_vowels: bool,
    pub restore_english: bool,
    pub esc_restores_keys: bool,
    /// "hoà" rather than "hòa"
    pub modern_tone: bool,
    pub foreign_consonants: bool,
    pub check_spelling: bool,
    pub capitalize_sentences: bool,
}

/// bamboo-core ends a word by itself when it gets longer
const LONGEST: usize = 28;

#[derive(Clone, Default)]
struct Word {
    shown: String,
    keys: String,
    /// What to repeat to open the word again, `None` for Backspace
    steps: Vec<Option<char>>,
    /// Not Vietnamese any more, so each key types itself
    literal: bool,
    /// Backspace took more than the last key, so `keys` don't tell what was meant
    edited: bool,
}

struct Closed {
    word: Word,
    before: String,
    /// What was typed after it
    separators: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Sentence {
    Inside,
    Ended,
    New,
}

pub struct Engine {
    bamboo: Bamboo,
    /// To see what other keys would give
    spare: Bamboo,
    options: Options,
    shortcuts: Vec<(String, String)>,
    word: Word,
    /// What stands right before the word, without a space
    before: String,
    closed: Option<Closed>,
    context: Context,
    sentence: Sentence,
}

/// The first use of the words takes a few milliseconds
pub fn load_words() {
    std::hint::black_box((words::vietnamese("anh"), words::english("the")));
}

impl Engine {
    pub fn new(options: Options) -> Self {
        Self {
            bamboo: bamboo(options),
            spare: bamboo(options),
            options,
            shortcuts: Vec::new(),
            word: Word::default(),
            before: String::new(),
            closed: None,
            context: Context::default(),
            sentence: Sentence::Inside,
        }
    }

    /// The triggers in lower case
    pub fn set(&mut self, options: Options, shortcuts: Vec<(String, String)>) {
        if self.options != options {
            self.bamboo = bamboo(options);
            self.spare = bamboo(options);
            self.options = options;
        }
        self.shortcuts = shortcuts;
        // The longest that fits wins
        self.shortcuts
            .sort_by_key(|(trigger, _)| std::cmp::Reverse(trigger.chars().count()));
        self.forget();
    }

    /// The caret may be anywhere now
    pub fn forget(&mut self) {
        self.start_word();
        self.before.clear();
        self.closed = None;
        self.context = Context::default();
        self.sentence = Sentence::Inside;
    }

    /// How long the word being typed is
    pub fn word_len(&self) -> usize {
        self.word.shown.chars().count()
    }

    fn start_word(&mut self) {
        self.word = Word::default();
        self.bamboo.reset();
    }

    /// `None` to let the key through
    pub fn press(&mut self, key: Key) -> Option<Edit> {
        match key {
            Key::Char(c) if self.composes(c) => self.type_char(c),
            Key::Char(c) => self.end_word(Some(c)),
            Key::Enter => {
                let edit = self.end_word(None);
                self.forget();
                self.sentence = Sentence::New;
                edit
            }
            Key::Backspace => self.erase(),
            Key::Esc => {
                let changed = self.options.esc_restores_keys && self.word.shown != self.word.keys;
                let edit = changed.then(|| Edit {
                    erase: self.word_len(),
                    text: self.word.keys.chars().collect(),
                    then_key: true,
                });
                self.forget();
                edit
            }
        }
    }

    fn composes(&self, c: char) -> bool {
        let bracket = self.options.vietnamese
            && !self.options.vni
            && self.options.brackets_type_vowels
            && matches!(c, '[' | ']' | '{' | '}');
        c.is_ascii_alphabetic() || c.is_ascii_digit() && !self.word.shown.is_empty() || bracket
    }

    fn type_char(&mut self, typed: char) -> Option<Edit> {
        let mut c = typed;
        if std::mem::replace(&mut self.sentence, Sentence::Inside) == Sentence::New
            && self.options.capitalize_sentences
        {
            c = c.to_ascii_uppercase();
        }
        let old = self.word.shown.clone();
        self.step(Some(c));
        difference(&old, &self.word.shown, typed)
    }

    fn step(&mut self, step: Option<char>) {
        self.word.steps.push(step);
        let Some(c) = step else {
            return self.step_back();
        };
        let word = &mut self.word;
        word.literal |= !self.options.vietnamese
            || word.steps.len() > LONGEST
            || c.is_ascii_digit() && !self.options.vni
            // "HĐ" after Backspace: the next letter would undo the "Đ"
            || word.edited && word.shown.chars().skip(1).any(|c| "đĐ".contains(c)) && is_abbreviation(&word.shown);
        word.keys.push(c);
        if word.literal {
            word.shown.push(c);
            return;
        }
        self.bamboo.process_key(c, Mode::Vietnamese);
        word.shown = self.bamboo.output().into_owned();
        if self.options.vni || word.edited {
            return;
        }
        if let Some(short) = no_syllable(&word.keys) {
            word.shown = short;
        } else if let Some(drawn_out) = self.drawn_out() {
            self.word.shown = drawn_out;
            self.word.literal = true;
        } else if let Some(sorted) = self.with_tone_last() {
            self.word.shown = sorted;
        }
    }

    fn step_back(&mut self) {
        let word = &mut self.word;
        word.edited |= word.shown != word.keys;
        word.keys.pop();
        if word.literal {
            word.shown.pop();
        } else if word.shown == self.bamboo.output_str() {
            self.bamboo.remove_last_output_char();
            word.shown = self.bamboo.output().into_owned();
        } else {
            word.shown.pop();
            self.bamboo.rebuild_from_text(&word.shown);
        }
    }

    fn compose(&mut self, keys: &str) -> String {
        self.spare.reset();
        self.spare.process_str(keys, Mode::Vietnamese);
        self.spare.output().into_owned()
    }

    /// "mufaaa" → "mùaa": the second "a" was meant as a mark for a moment, the third tells that all
    /// of them are just letters
    fn drawn_out(&mut self) -> Option<String> {
        let keys = self.word.keys.clone();
        let last = keys.chars().next_back().filter(|c| "aeoAEO".contains(*c))?;
        let same = |c: char| c.eq_ignore_ascii_case(&last);
        let before = keys.trim_end_matches(same);
        let letters = &keys[before.len()..];
        if letters.len() < 3 || self.word.shown.is_ascii() {
            return None;
        }
        Some(self.compose(before) + &letters[1..])
    }

    /// "qusee" → "quế": bamboo-core refuses a tone typed between some vowels
    fn with_tone_last(&mut self) -> Option<String> {
        let keys = self.word.keys.clone();
        if !self.options.check_spelling || self.bamboo.is_valid_prefix() {
            return None;
        }
        let vowel = keys.find(|c: char| "aeiouyAEIOUY".contains(c))?;
        let mut tones = keys[vowel..].match_indices(|c: char| "sfrxjSFRXJ".contains(c));
        let (at, tone) = tones.next()?;
        if tones.next().is_some() || words::english(&keys.to_lowercase()) > 0 {
            return None;
        }
        let at = vowel + at;
        let sorted = self.compose(&format!("{}{}{tone}", &keys[..at], &keys[at + 1..]));
        words::vietnamese(&sorted.to_lowercase()).map(|_| sorted)
    }
    fn erase(&mut self) -> Option<Edit> {
        self.sentence = Sentence::Inside;
        if !self.word.shown.is_empty() {
            let mut expected = self.word.shown.clone();
            expected.pop();
            let old = self.word.shown.clone();
            self.step(None);
            if self.word.shown.is_empty() {
                self.start_word();
            }
            if self.word.shown == expected {
                return None;
            }
            // The tone moved to another vowel
            return difference(&old, &self.word.shown, '\0');
        }
        if let Some(closed) = &mut self.closed {
            closed.separators -= 1;
            if closed.separators == 0 {
                let Closed { word, before, .. } = self.closed.take()?;
                self.bamboo.reset();
                self.word = Word::default();
                self.before = before;
                if word.literal {
                    self.word = word;
                } else {
                    for step in word.steps {
                        self.step(step);
                    }
                }
                return None;
            }
        }
        self.before.pop();
        None
    }

    /// `end`: the key that does it, `None` for Enter
    fn end_word(&mut self, end: Option<char>) -> Option<Edit> {
        if let Some(edit) = end.and_then(|c| self.symbol_shortcut(c)) {
            return Some(edit);
        }
        let empty = self.word.shown.is_empty();
        let old = self.word.shown.clone();
        let mut edit = None;
        let mut expanded = false;
        if !empty {
            if let Some((erase, text)) = self.shortcut() {
                expanded = true;
                edit = Some((erase, text));
            } else {
                if let Some(english) = self.english() {
                    self.word.shown = english;
                    self.word.literal = true;
                    let change = difference(&old, &self.word.shown, '\0');
                    edit = change.map(|edit| (edit.erase, edit.text));
                }
                let lower = |text: &str| text.to_lowercase();
                self.context
                    .follow(&lower(&self.word.keys), &lower(&self.word.shown));
            }
        }
        self.follow_sentence(end, !empty);

        let word = std::mem::take(&mut self.word);
        self.bamboo.reset();
        let before = self.before.clone();
        self.before.push_str(&word.shown);
        self.before.extend(end);
        if end == Some(' ') || expanded {
            self.before.clear();
            self.before.extend(end.filter(|c| *c != ' '));
        }
        if expanded {
            self.closed = None;
        } else if !empty {
            self.closed = Some(Closed {
                word,
                before,
                separators: 1,
            });
        } else if let Some(closed) = &mut self.closed {
            closed.separators += 1;
        }
        edit.map(|(erase, mut text)| {
            let space = end == Some(' ');
            text.extend(space.then_some(' '));
            Edit {
                erase,
                text,
                then_key: !space,
            }
        })
    }

    fn follow_sentence(&mut self, end: Option<char>, after_word: bool) {
        self.sentence = match (end, self.sentence) {
            (Some('.' | '!' | '?'), _) if after_word || !self.before.is_empty() => {
                self.context.end_sentence();
                Sentence::Ended
            }
            (Some(' '), Sentence::Ended) => Sentence::New,
            (Some(' ' | '"' | '\'' | '(' | ')' | '[' | ']'), now) if !after_word => now,
            _ => Sentence::Inside,
        };
    }

    /// At the end of a word: what its keys spell in English, if that is what they were for
    fn english(&self) -> Option<String> {
        let Word { shown, keys, .. } = &self.word;
        if !self.options.restore_english
            || !self.options.check_spelling
            || self.word.literal
            || self.word.edited
        {
            return None;
        }
        // "Therere": a tone and a mark both taken away again
        let once = keys.get(..keys.len().saturating_sub(2))?;
        let (typed, typed_once) = (keys.to_lowercase(), once.to_lowercase());
        let twice = typed_once.len() > 2 && typed_once.ends_with(&typed[once.len()..]);
        if twice && words::english(&typed) == 0 && words::english(&typed_once) > 0 {
            return Some(once.to_owned());
        }
        (shown != keys && self.was_english(&shown.to_lowercase(), &typed)).then(|| keys.clone())
    }

    /// Both in lower case
    fn was_english(&self, shown: &str, keys: &str) -> bool {
        if self.context.makes_english(keys) {
            return true;
        }
        let word = words::vietnamese(shown);
        let english = words::english(keys);
        if shown.is_ascii() {
            // The same key twice takes a mark away on purpose: "torr" → "tor", unlike "dusts"
            // But a long word that we don't know is more likely just written so: "Geoffrey"
            let twice = |letters: &str| {
                let mut pairs = keys.as_bytes().windows(2);
                pairs.any(|two| two[0] == two[1] && letters.as_bytes().contains(&two[0]))
            };
            let on_purpose = twice("aeodwxj") || twice("sfr") && keys.len() < 7;
            let known = words::english(shown);
            return english > known || !on_purpose && known == 0 && word.is_none();
        }
        // English words this common are not given up for a rare Vietnamese one
        const COMMON: u32 = 30;
        if shown == "đ"
            || no_syllable(keys).is_some()
            || is_drawn_out(shown)
            || self.context.keeps_vietnamese(keys)
            || word.is_some_and(|count| count > 0 || english < COMMON)
        {
            return false;
        }
        english > 0 || !self.bamboo.is_valid_word() || has_wrong_c(shown)
    }
    /// How much to erase and what to type instead
    fn shortcut(&self) -> Option<(usize, Vec<char>)> {
        let lower = |text: &str| text.to_lowercase();
        [&self.word.shown, &self.word.keys]
            .into_iter()
            .find_map(|word| {
                let run = format!("{}{word}", self.before);
                self.shortcuts.iter().find_map(|(trigger, text)| {
                    let start = run.len().checked_sub(trigger.len())?;
                    // Not a part of the word
                    if start > self.before.len() || !run.is_char_boundary(start) {
                        return None;
                    }
                    let found = &run[start..];
                    let fits = lower(found) == *trigger
                        && run[..start]
                            .chars()
                            .next_back()
                            .is_none_or(|c| "-([{<\"'*_".contains(c) || c == '>');
                    let in_front = self.before.len() - start;
                    let erase = self.before[self.before.len() - in_front..].chars().count()
                        + self.word_len();
                    fits.then(|| (erase, in_case_of(found, text)))
                })
            })
    }

    /// "->" and the like work at once, whatever is before them
    fn symbol_shortcut(&mut self, c: char) -> Option<Edit> {
        let mut run = format!("{}{}", self.before, self.word.shown);
        run.push(c);
        let (trigger, text) = self.shortcuts.iter().find(|(trigger, _)| {
            !trigger.chars().any(char::is_alphabetic) && run.ends_with(trigger.as_str())
        })?;
        let edit = Edit {
            erase: trigger.chars().count() - 1,
            text: text.chars().collect(),
            then_key: false,
        };
        self.start_word();
        self.before.clear();
        self.closed = None;
        Some(edit)
    }
}

fn bamboo(options: Options) -> Bamboo {
    let method = if options.vni {
        InputMethod::vni()
    } else {
        InputMethod::telex()
    };
    let config = Config::builder()
        .auto_correct(options.check_spelling)
        .extended_onsets(options.foreign_consonants)
        // bamboo-core calls these the other way round
        .tone_style(if options.modern_tone {
            ToneStyle::Traditional
        } else {
            ToneStyle::Modern
        })
        .w2u_mode(if options.w_types_u_horn && !options.vni {
            W2uMode::Everywhere
        } else {
            W2uMode::Disabled
        })
        .bracket_mode(if options.brackets_type_vowels && !options.vni {
            BracketMode::Everywhere
        } else {
            BracketMode::Disabled
        })
        .build();
    let mut bamboo = Bamboo::with_config(method, config);
    bamboo.set_full_text_tracking(false);
    bamboo
}

/// "áaaa", "mùaa": the same vowel over and over is meant
fn is_drawn_out(word: &str) -> bool {
    let mut letters = word.chars().rev();
    let last = letters.next();
    last == letters.next() && last.is_some_and(|c| "aeiouy".contains(c))
}

/// No vowels, so no tones or marks to come either
fn is_abbreviation(text: &str) -> bool {
    !text.contains(|c: char| {
        !c.is_alphabetic() || !c.is_ascii() && !"đĐ".contains(c) || "aeiouywAEIOUYW".contains(c)
    })
}

/// "cề" is written "kề", which bamboo-core lets pass
fn has_wrong_c(word: &str) -> bool {
    let mut letters = word.chars();
    letters.next() == Some('c')
        && letters
            .next()
            .is_some_and(|c| "eéèẻẽẹêếềểễệiíìỉĩị".contains(c))
}

/// What bamboo-core leaves alone since it only knows syllables: "đc", "HĐND", "Lênin"
fn no_syllable(keys: &str) -> Option<String> {
    const JOINED: [(&str, &str); 8] = [
        ("axits", "axít"),
        ("bazow", "bazơ"),
        ("hmoong", "hmông"),
        ("kitoo", "kitô"),
        ("leenin", "lênin"),
        ("mootoo", "môtô"),
        ("ootoo", "ôtô"),
        ("ooxy", "ôxy"),
    ];
    let lower = keys.to_ascii_lowercase();
    if let Some((_, word)) = JOINED.iter().find(|(typed, _)| *typed == lower) {
        return Some(in_case_of(keys, word).into_iter().collect());
    }
    // "HDD" and "add" are no Vietnamese abbreviations
    let at = lower.find("dd")?;
    let (before, after) = (&keys[..at], &keys[at + 2..]);
    if after.is_empty()
        || lower[at..].starts_with("ddd")
        || !is_abbreviation(before)
        || !is_abbreviation(after)
    {
        return None;
    }
    let stroke = if keys[at..].starts_with('D') {
        'Đ'
    } else {
        'đ'
    };
    Some(format!("{before}{stroke}{after}"))
}
/// "Ko" gives "Không", "KO" gives "KHÔNG"
fn in_case_of(trigger: &str, text: &str) -> Vec<char> {
    let mut letters = trigger.chars().filter(|c| c.is_alphabetic());
    let first = letters.next().is_some_and(char::is_uppercase);
    let rest: Vec<char> = letters.collect();
    if first && !rest.is_empty() && rest.iter().all(|c| c.is_uppercase()) {
        text.to_uppercase().chars().collect()
    } else if first {
        let mut text = text.chars();
        let first = text.next().into_iter().flat_map(char::to_uppercase);
        first.chain(text).collect()
    } else {
        text.chars().collect()
    }
}

/// `None` when the key itself does just that
fn difference(old: &str, new: &str, typed: char) -> Option<Edit> {
    let same = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let erase = old.chars().count() - same;
    let text: Vec<char> = new.chars().skip(same).collect();
    let by_itself = erase == 0 && text == [typed];
    (!by_itself).then_some(Edit {
        erase,
        text,
        then_key: false,
    })
}
