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
    starts_sentence: bool,
    /// How many keys were typed, also those taken back
    typed: usize,
}

/// A word before the one being typed. Backspace opens it again.
struct Closed {
    word: Word,
    before: String,
    /// What was typed after it
    separators: String,
    /// As it was before the word
    context: Context,
    /// `before` when the word was typed: a shortcut may have taken some of it
    typed_after: String,
}

impl Closed {
    const MOST: usize = 10;

    /// What stands right before the next word, without a space
    fn text_before_next(&self) -> String {
        let text = format!("{}{}{}", self.before, self.word.shown, self.separators);
        text.rsplit(' ').next().unwrap_or_default().to_owned()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sentence {
    Inside,
    Ended,
    New,
}

impl Sentence {
    /// `after_text`: something other than a space is right before `end`
    fn then(self, end: Option<char>, after_word: bool, after_text: bool) -> Self {
        match (end, self) {
            (Some('.' | '!' | '?'), _) if after_text => Self::Ended,
            (Some(' '), Self::Ended) => Self::New,
            (Some(' ' | '"' | '\'' | '(' | ')' | '[' | ']'), now) if !after_word => now,
            _ => Self::Inside,
        }
    }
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
    /// The last one is the nearest
    closed: Vec<Closed>,
    context: Context,
    sentence: Sentence,
    /// The only letter of a sentence, taken back: typed again, it is meant to stay small
    small: Option<char>,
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
            closed: Vec::new(),
            context: Context::default(),
            sentence: Sentence::Inside,
            small: None,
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
        self.closed.clear();
        self.context = Context::default();
        self.sentence = Sentence::Inside;
        self.small = None;
    }

    /// The focus moved, and not by a key or click that was seen. An editor may do that itself after
    /// Enter: the next letter still starts a sentence.
    pub fn focus_moved(&mut self) {
        let new = self.word.shown.is_empty() && self.sentence == Sentence::New;
        self.forget();
        if new {
            self.sentence = Sentence::New;
        }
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
        let small = self.small.take() == Some(typed);
        if std::mem::replace(&mut self.sentence, Sentence::Inside) == Sentence::New {
            self.word.starts_sentence = true;
            if self.options.capitalize_sentences && !small {
                c = c.to_ascii_uppercase();
            }
        }
        let old = self.word.shown.clone();
        self.step(Some(c));
        self.word.typed += 1;
        difference(&old, &self.word.shown, typed)
    }

    fn step(&mut self, step: Option<char>) {
        self.word.steps.push(step);
        let Some(c) = step else {
            return self.step_back();
        };
        if c.is_ascii_digit() && !self.options.vni {
            // "test1", but "nhà1"
            if let Some(english) = self.english(Some(c)) {
                self.word.shown = english;
            }
        }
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
        let composed = self.bamboo.output().into_owned();
        if composed.is_empty() || self.bamboo.just_committed() {
            // bamboo-core has ended the word by itself, for example at the bracket of "list["
            word.keys.pop();
            let english = self.english(None);
            let word = &mut self.word;
            word.shown = english.unwrap_or(std::mem::take(&mut word.shown));
            word.shown.push(c);
            word.keys.push(c);
            word.literal = true;
            return;
        }
        word.shown = composed;
        if word.edited {
            return;
        }
        let telex = !self.options.vni;
        if let Some(short) = self.no_syllable(&self.word.keys) {
            self.word.shown = short;
        } else if let Some(drawn_out) = self.drawn_out().filter(|_| telex) {
            self.word.shown = drawn_out;
            self.word.literal = true;
        } else if let Some(sorted) = self.with_tone_last() {
            self.word.shown = sorted;
        } else if let Some(stretched) = self.stretched() {
            self.word.shown = stretched;
            self.word.literal = true;
        }
    }

    fn replay(&mut self, steps: impl IntoIterator<Item = Option<char>>) {
        self.start_word();
        for step in steps {
            self.step(step);
        }
    }

    /// The word as if the last key had never been typed. That is what Backspace means when it
    /// looks the same, and also after a slip that turned the word into its keys: "vieetjk" → "việt".
    fn without_last_key(&mut self) -> bool {
        if self.word.edited || !self.options.vietnamese {
            return false;
        }
        let old = self.word.clone();
        let mut kept = old.keys.chars();
        let slip = kept.next_back().is_some_and(char::is_alphabetic)
            && old.shown == old.keys
            && !words::begin_english(&old.keys.to_lowercase());
        self.replay(kept.map(Some));
        let looks_the_same = old.shown.strip_suffix(|_| true) == Some(&*self.word.shown);
        if !looks_the_same && !slip {
            self.replay(old.steps.iter().copied());
            self.word = old;
            return false;
        }
        self.word.starts_sentence = old.starts_sentence;
        self.word.typed = old.typed;
        true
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

    /// "KieenTV" → "KiênTV", but "MaxID"
    fn name_and_initials(&mut self) -> Option<String> {
        let Word { shown, keys, .. } = &self.word;
        let name = keys.trim_end_matches(|c: char| c.is_ascii_uppercase());
        let initials = keys[name.len()..].to_owned();
        if shown != keys
            || self.word.literal
            || self.word.edited
            || initials.len() < 2
            || !name.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            || words::english(&name.to_lowercase()) > 0
        {
            return None;
        }
        let name = name.to_owned();
        let name = self.compose(&name);
        let known = !name.is_ascii() && words::vietnamese(&name.to_lowercase()) > Some(0);
        known.then(|| name + &initials)
    }

    /// "thooiii" → "thôiii", "vaanggg" → "vânggg": bamboo-core would give the keys back
    fn stretched(&mut self) -> Option<String> {
        let keys = self.word.keys.clone();
        let last = keys.chars().next_back().filter(char::is_ascii_alphabetic)?;
        let once = keys
            .trim_end_matches(|c: char| c.eq_ignore_ascii_case(&last))
            .len()
            + 1;
        // "resettle", "Waals"
        let least = if "aeiouyAEIOUY".contains(last) { 1 } else { 2 };
        if self.word.shown != keys
            || once == 1
            || keys.len() < once + least
            || keys.starts_with(['w', 'W'])
        {
            return None;
        }
        if words::begin_english(&keys.to_lowercase()) {
            return None;
        }
        // "nafoo": the tone may come before the vowels that are too many
        let after_tone = keys[..once - 1].ends_with(|c| self.is_tone_key(c));
        let ends = [Some(once), after_tone.then_some(once - 1)];
        ends.into_iter().flatten().find_map(|end| {
            let word = self.compose(&keys[..end]);
            let known = words::vietnamese(&word.to_lowercase()) > Some(0);
            (known && !word.is_ascii()).then(|| word + &keys[end..])
        })
    }

    fn is_tone_key(&self, c: char) -> bool {
        let keys = if self.options.vni {
            "12345"
        } else {
            "sfrxjSFRXJ"
        };
        keys.contains(c)
    }

    /// "qusee" → "quế": bamboo-core refuses a tone typed between some vowels
    fn with_tone_last(&mut self) -> Option<String> {
        let keys = self.word.keys.clone();
        if !self.options.check_spelling || self.bamboo.is_valid_prefix() {
            return None;
        }
        let lower = keys.to_lowercase();
        let vowel = keys.find(|c: char| "aeiouyAEIOUY".contains(c))?;
        let is_tone = |c: char| self.is_tone_key(c);
        let tones: Vec<char> = lower[vowel..].chars().filter(|c| is_tone(*c)).collect();
        let least = match &tones[..] {
            [_] if !self.options.vni && words::english(&lower) == 0 => None,
            // "vieetfj" → "việt": the first one was a slip. But "rotors" and "rafts" are plurals.
            [before, last]
                if before != last
                    && (*last != 's'
                        || ["fs", "xs", "js"].iter().any(|two| lower.ends_with(two)))
                    && !words::begin_english(&lower) =>
            {
                Some(0)
            }
            _ => return None,
        };
        let tone = keys.chars().rfind(|c| is_tone(*c))?;
        let letters = keys[vowel..].replace(is_tone, "");
        let sorted = self.compose(&format!("{}{letters}{tone}", &keys[..vowel]));
        (words::vietnamese(&sorted.to_lowercase()) > least).then_some(sorted)
    }

    fn erase(&mut self) -> Option<Edit> {
        self.sentence = Sentence::Inside;
        self.small = None;
        if !self.word.shown.is_empty() {
            let mut expected = self.word.shown.clone();
            expected.pop();
            let old = self.word.shown.clone();
            if !self.without_last_key() {
                self.step(None);
            }
            if self.word.shown.is_empty() {
                if self.word.starts_sentence {
                    self.sentence = Sentence::New;
                    self.small = old
                        .chars()
                        .next()
                        .filter(|_| self.word.typed == 1)
                        .map(|c| c.to_ascii_lowercase());
                }
                self.start_word();
            }
            if self.word.shown == expected {
                return None;
            }
            // The tone moved to another vowel
            return difference(&old, &self.word.shown, '\0');
        }
        let Some(mut closed) = self.closed.pop() else {
            self.before.pop();
            return None;
        };
        closed.separators.pop();
        if !closed.separators.is_empty() {
            self.before = closed.text_before_next();
            let mut after_word = true;
            for c in closed.separators.chars() {
                self.sentence = self.sentence.then(Some(c), after_word, true);
                after_word = false;
            }
            self.closed.push(closed);
            return None;
        }
        self.before = closed.before;
        self.context = closed.context;
        let word = closed.word;
        if word.literal {
            self.start_word();
            self.word = word;
        } else {
            self.replay(word.steps);
            self.word.starts_sentence = word.starts_sentence;
            self.word.typed = word.typed;
        }
        None
    }

    /// Opens the last word again as it was before the key that ended it changed it. Gives what it
    /// looks like then.
    pub fn take_back(&mut self) -> Option<&str> {
        let closed = self.closed.pop()?;
        self.replay(closed.word.steps);
        self.word.starts_sentence = closed.word.starts_sentence;
        self.word.typed = closed.word.typed;
        self.before = closed.typed_after;
        self.context = closed.context;
        self.sentence = Sentence::Inside;
        Some(&self.word.shown)
    }

    /// `end`: the key that does it, `None` for Enter
    fn end_word(&mut self, end: Option<char>) -> Option<Edit> {
        if let Some(edit) = end.and_then(|c| self.symbol_shortcut(c)) {
            return Some(edit);
        }
        let empty = self.word.shown.is_empty();
        let old = self.word.shown.clone();
        let initials = self.name_and_initials();
        let mut edit = None;
        let mut expanded = false;
        let context = self.context;
        let typed_after = self.before.clone();
        let mut before = self.before.clone();
        if !empty {
            if let Some((erase, text)) = self.shortcut() {
                expanded = true;
                for _ in self.word_len()..erase {
                    before.pop();
                }
                self.word.shown = text.iter().collect();
                self.word.keys = self.word.shown.clone();
                self.word.literal = true;
                self.word.edited = true;
                edit = Some((erase, text));
            } else {
                if let Some(english) = initials.or_else(|| self.english(end)) {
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
        self.before.push_str(&word.shown);
        self.before.extend(end);
        if end == Some(' ') || expanded {
            self.before.clear();
            self.before.extend(end.filter(|c| *c != ' '));
        }
        if !empty {
            if self.closed.len() == Closed::MOST {
                self.closed.remove(0);
            }
            self.closed.push(Closed {
                word,
                before,
                separators: end.into_iter().collect(),
                context,
                typed_after,
            });
        } else if let Some(closed) = self.closed.last_mut() {
            closed.separators.extend(end);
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
        let after_text = after_word || !self.before.is_empty();
        self.sentence = self.sentence.then(end, after_word, after_text);
        if self.sentence == Sentence::Ended && matches!(end, Some('.' | '!' | '?')) {
            self.context.end_sentence();
        }
    }

    /// At the end of a word, or at a digit: what its keys spell in English, if that is what they
    /// were for. `next` is the key that comes after them.
    fn english(&self, next: Option<char>) -> Option<String> {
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
        let in_code = match next {
            // Hardly anybody numbers "lít" or "ư" without a space
            Some(c) if c.is_ascii_digit() => typed == "w" || context::in_both_languages(&typed),
            Some('(') => context::names_function(keys),
            _ => false,
        };
        let command = matches!(&*self.before, "/" | "-" | "--");
        if in_code || command && context::names_command(&typed) {
            return Some(keys.clone());
        }
        if let Some(word) = without_third_vowel(keys) {
            return Some(word);
        }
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
            let on_purpose = twice("aeodwxj0123456789") || twice("sfr") && keys.len() < 7;
            let known = words::english(shown);
            return english > known || !on_purpose && known == 0 && word.is_none();
        }
        // English words this common are not given up for a rare Vietnamese one
        const COMMON: u32 = 30;
        if shown == "đ"
            || self.no_syllable(keys).is_some()
            || is_drawn_out(shown)
            || self.context.keeps_vietnamese(keys)
            || word.is_some_and(|count| count > 0 || english < COMMON)
        {
            return false;
        }
        english > 0 || !self.bamboo.is_valid_word() || has_wrong_c(shown)
    }

    fn no_syllable(&self, keys: &str) -> Option<String> {
        let after_digit = self.before.ends_with(|c: char| c.is_ascii_digit());
        if self.options.vni {
            no_syllable(&vni_to_telex(keys), after_digit)
        } else {
            no_syllable(keys, after_digit)
        }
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
        self.closed.clear();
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

/// "boook" → "book": the third vowel was to take the mark of the second away again
fn without_third_vowel(keys: &str) -> Option<String> {
    let lower = keys.to_lowercase();
    if words::english(&lower) > 0 {
        return None;
    }
    ["ooo", "eee"].iter().find_map(|three| {
        let at = lower.find(three)?;
        let word = [&keys[..at + 2], &keys[at + 3..]].concat();
        (words::english(&word.to_lowercase()) > 0).then_some(word)
    })
}

/// The marks only, as [`no_syllable`] knows no tones: "hd9nd" → "hddnd"
fn vni_to_telex(keys: &str) -> String {
    let mut telex = String::new();
    for c in keys.chars() {
        let last = telex.chars().next_back().unwrap_or_default();
        telex.push(match (c, last.to_ascii_lowercase()) {
            ('9', 'd') | ('6', 'a' | 'e' | 'o') => last,
            ('7', 'o' | 'u') | ('8', 'a') if last.is_uppercase() => 'W',
            ('7', 'o' | 'u') | ('8', 'a') => 'w',
            _ => c,
        });
    }
    telex
}

/// What bamboo-core leaves alone since it only knows syllables: "đc", "HĐND", "Lênin", "đag"
fn no_syllable(keys: &str, after_digit: bool) -> Option<String> {
    const TECHNICAL: [&str; 3] = ["ddns", "hdds", "sdds"];
    const JOINED: [(&str, &str); 24] = [
        ("axits", "axít"),
        ("bazow", "bazơ"),
        ("ddioots", "điốt"),
        ("ddoola", "đôla"),
        ("hmoong", "hmông"),
        ("ioots", "iốt"),
        ("kiloogam", "kilôgam"),
        ("kitoo", "kitô"),
        ("leenin", "lênin"),
        ("mnoong", "mnông"),
        ("mootoo", "môtô"),
        ("nitow", "nitơ"),
        ("ootoo", "ôtô"),
        ("ooxy", "ôxy"),
        ("pawh", "păh"),
        ("phanxicoo", "phanxicô"),
        ("phaoloo", "phaolô"),
        ("pheeroo", "phêrô"),
        ("pianoo", "pianô"),
        ("proong", "prông"),
        ("soocoola", "sôcôla"),
        ("teereesa", "têrêsa"),
        ("uwcln", "ưcln"),
        ("xtieeng", "xtiêng"),
    ];
    let lower = keys.to_ascii_lowercase();
    if let Some((_, word)) = JOINED.iter().find(|(typed, _)| *typed == lower) {
        return Some(in_case_of(keys, word).into_iter().collect());
    }
    let at = lower.find("dd")?;
    let (before, after) = (&keys[..at], &keys[at + 2..]);
    let fits = if after.is_empty() {
        // "QĐ", "HĐLĐ" and "50kđ", but "HDD" and "TDD"
        match &lower[..at] {
            "" => false,
            "k" => after_digit,
            before => before.len() > 1 || "qngc".contains(before),
        }
    } else {
        is_abbreviation(after) || before.is_empty() && has_no_mark_keys(after)
    };
    if !fits
        || lower[at..].starts_with("ddd")
        || !is_abbreviation(before)
        || TECHNICAL.contains(&&*lower)
        || keys == "DDR"
    {
        return None;
    }
    let stroked = keys[at..].replace("DD", "Đ").replace("dd", "đ");
    let mixed = [("Dd", "Đ"), ("dD", "đ")];
    let stroked = mixed
        .into_iter()
        .fold(stroked, |text, (typed, stroke)| text.replace(typed, stroke));
    Some(format!("{before}{stroked}"))
}

/// Small letters that change nothing before them: "ag" of "đag"
fn has_no_mark_keys(letters: &str) -> bool {
    let once = |vowel| letters.matches(vowel).count() < 2;
    letters
        .chars()
        .all(|c| c.is_ascii_lowercase() && !"dfjrswxz".contains(c))
        && ['a', 'e', 'o'].into_iter().all(once)
}

/// "Ko" gives "Không", "KO" gives "KHÔNG". A text with capitals of its own stays as it is: "Việt
/// Nam" for "VN".
fn in_case_of(trigger: &str, text: &str) -> Vec<char> {
    if text.contains(char::is_uppercase) {
        return text.chars().collect();
    }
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
