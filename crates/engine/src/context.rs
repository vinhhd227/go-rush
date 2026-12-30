//! Whether the sentence being typed is English, judged by the words before.
//!
//! Some keys spell a word in both languages: "this" also types "thí", "been" types "bên". The word
//! alone can't tell, but after "have" it is English, and after "đang" it is Vietnamese.
//!
//! The lists come from counting two million English sentences and 36,000 Vietnamese ones, many of
//! them with English words in between. Words that Vietnamese needs far more often are left out on
//! purpose, since no context makes up for spoiling them: "sex" is "sẽ", "cos" is "có", "gif" is
//! "gì", "conf" is "còn", "thus" is "thú".

use crate::words;

/// English whatever comes before: hardly anybody writes what they type in Vietnamese
const ALWAYS: &[&str] = &[
    "arms", "axis", "bars", "basis", "burst", "cars", "cheers", "chose", "defend", "didn", "docs",
    "donors", "esc", "harm", "honor", "if", "isn", "keen", "laura", "mars", "mary", "oasis",
    "reset", "room", "sofa", "sons", "taxi", "term", "terms", "test", "turn", "verse", "virus",
    "visa", "wars", "worst",
];

/// English unless a Vietnamese word comes right before: "hơ", "hí" have no other keys, and nobody
/// needs the English word there
const UNLESS_VIETNAMESE: &[&str] = &["here", "his", "how", "was"];

/// English after one English word
const AFTER_ONE: &[&str] = &[
    "air", "arm", "bar", "beer", "bees", "best", "bits", "boost", "boots", "box", "burn", "bus",
    "caps", "cast", "cats", "chair", "chairs", "chef", "chest", "chips", "corn", "cost", "cups",
    "cuts", "dad", "dawn", "days", "deer", "gaps", "gas", "has", "hasn", "hero", "hist", "hits",
    "horn", "host", "is", "keeps", "lawn", "lens", "lets", "lips", "list", "lost", "lots", "low",
    "most", "must", "nest", "noon", "nor", "now", "of", "os", "owns", "photos", "rats", "rays",
    "rest", "roof", "row", "rows", "runs", "see", "seen", "sense", "sets", "sir", "surf", "tax",
    "thee", "there", "these", "this", "tips", "tops", "trans", "tree", "trust", "ups", "us", "usa",
    "vary", "vast", "won",
];

/// Common enough in Vietnamese to need two English words before
const AFTER_TWO: &[&str] = &[
    "as", "bee", "beef", "been", "bow", "car", "did", "hair", "hats", "its", "last", "max", "mix",
    "moon", "nuts", "own", "queen", "roots", "six", "songs", "theme", "too",
];

/// In the Vietnamese dictionary too, or too short to trust otherwise, but nearly always English
const ENGLISH: &[&str] = &[
    "am", "at", "be", "by", "day", "don", "go", "he", "him", "i", "it", "men", "mom", "my", "on",
    "or", "ran", "re", "run", "say", "sun", "ten", "than", "the", "then", "up", "we",
];

/// Short words are too often abbreviations to tell anything, except these
const VIETNAMESE: &[&str] = &[
    "ba", "ca", "da", "em", "ga", "ho", "ma", "ra", "ta", "tu", "xa",
];

/// Common in both languages, so they say nothing
const EITHER: &[&str] = &[
    "a", "an", "can", "do", "in", "long", "man", "may", "me", "no", "o", "so", "to", "u", "ve",
];

/// How many English words must come before `typed` for it to be English too
fn needed(typed: &str) -> Option<u8> {
    if UNLESS_VIETNAMESE.contains(&typed) {
        return Some(0);
    }
    [ALWAYS, AFTER_ONE, AFTER_TWO]
        .iter()
        .position(|list| list.contains(&typed))
        .map(|index| index as u8)
}

/// The keys of an English word that also type a Vietnamese one
pub fn in_both_languages(typed: &str) -> bool {
    needed(typed).is_some()
}

/// Whether `keys` right before a "(" call a function: "MAX(A1", "list(". Lower case may still be
/// "có(" with its space forgotten.
pub fn names_function(keys: &str) -> bool {
    const FUNCTIONS: &[&str] = &["char", "ifs", "iserr", "var"];
    let typed = keys.to_lowercase();
    in_both_languages(&typed) || FUNCTIONS.contains(&&*typed) || keys == "COS"
}

/// Whether `typed` right after a "/" or "-" is a command: "/cost", "--host". A list may also start
/// with "-cả" or "-lát".
pub fn names_command(typed: &str) -> bool {
    needed(typed).is_some_and(|needed| needed < 2)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    /// English words since the last Vietnamese one, up to `MOST`
    english: u8,
    /// The last word that could tell was Vietnamese
    vietnamese: bool,
}

impl Context {
    const MOST: u8 = 2;

    /// `typed`: the keys of a word that also type Vietnamese, in lower case
    pub fn makes_english(self, typed: &str) -> bool {
        !self.keeps_vietnamese(typed) && needed(typed).is_some_and(|needed| self.english >= needed)
    }

    /// The Vietnamese word before makes `typed` Vietnamese as well
    pub fn keeps_vietnamese(self, typed: &str) -> bool {
        self.vietnamese && UNLESS_VIETNAMESE.contains(&typed)
    }

    /// The next sentence may be in the other language, though English often goes on
    pub fn end_sentence(&mut self) {
        self.vietnamese = false;
    }

    /// The word is complete: `typed` are its keys and `shown` what is left on the screen, both in
    /// lower case
    pub fn follow(&mut self, typed: &str, shown: &str) {
        if !shown.is_ascii() {
            match needed(typed) {
                // At the beginning of a sentence, nothing could tell yet: "this" of "this is"
                Some(0 | 1) if !self.vietnamese => self.english = self.english.max(1),
                Some(_) => {}
                None => self.follow_vietnamese(),
            }
            return;
        }
        if VIETNAMESE.contains(&shown) {
            self.follow_vietnamese();
            return;
        }
        let known = ENGLISH.contains(&shown) || needed(shown).is_some();
        if !known && (shown.len() < 3 || EITHER.contains(&shown)) {
            return;
        }
        if !known && words::vietnamese(shown).is_some() {
            self.follow_vietnamese();
        } else if known || words::english(shown) > 0 {
            self.english = (self.english + 1).min(Self::MOST);
            self.vietnamese = false;
        }
        // Anything else is a name or a number
    }

    fn follow_vietnamese(&mut self) {
        *self = Self {
            english: 0,
            vietnamese: true,
        };
    }
}
