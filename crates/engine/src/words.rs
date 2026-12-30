//! Words of both languages and how often they are used, see data/README.md

use std::collections::HashMap;
use std::sync::LazyLock;

type Words = LazyLock<HashMap<&'static str, u32>>;

static VIETNAMESE: Words = LazyLock::new(|| read(include_str!("../data/vi.txt")));
static ENGLISH: Words = LazyLock::new(|| read(include_str!("../data/en.txt")));

fn read(file: &'static str) -> HashMap<&'static str, u32> {
    file.lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(word, count)| Some((word, count.parse().ok()?)))
        .collect()
}

/// Per million words, 0 for a rare one and `None` for what is no word
pub fn vietnamese(word: &str) -> Option<u32> {
    // bamboo-core composes these, but doesn't take them for syllables
    const MISSING: [&str; 4] = ["gièm", "giẹp", "giềm", "giẻm"];
    let missing = MISSING.contains(&word).then_some(1);
    let count = VIETNAMESE.get(word).copied();
    let other = other_style(word).and_then(|other| VIETNAMESE.get(&*other).copied());
    count.max(other).or(missing)
}

/// "loà" for "lòa" and the other way round
fn other_style(word: &str) -> Option<String> {
    const FIRST: &str = "óaòaỏaõaọaóeòeỏeõeọeúyùyủyũyụy";
    const SECOND: &str = "oáoàoảoãoạoéoèoẻoẽoẹuýuỳuỷuỹuỵ";
    let (start, _) = word.char_indices().rev().nth(1)?;
    let (rest, end) = word.split_at(start);
    let pairs = |style: &'static str| {
        let letters: Vec<char> = style.chars().collect();
        letters.chunks(2).map(String::from_iter).collect::<Vec<_>>()
    };
    let (first, second) = (pairs(FIRST), pairs(SECOND));
    let swap = |from: &[String], to: &[String]| {
        let index = from.iter().position(|pair| pair == end)?;
        Some(format!("{rest}{}", to[index]))
    };
    swap(&first, &second).or_else(|| swap(&second, &first))
}

pub fn english(word: &str) -> u32 {
    ENGLISH.get(word).copied().unwrap_or(0)
}

/// Whether an English word starts with these letters
pub fn begin_english(letters: &str) -> bool {
    ENGLISH.keys().any(|word| word.starts_with(letters))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_places_of_the_tone_are_one_word() {
        assert_eq!(other_style("hoà").as_deref(), Some("hòa"));
        assert_eq!(other_style("thúy").as_deref(), Some("thuý"));
        assert_eq!(other_style("òa").as_deref(), Some("oà"));
        assert_eq!(other_style("hoàn"), None);
        assert_eq!(other_style("à"), None);
        assert_eq!(vietnamese("khoẻ"), vietnamese("khỏe"));
        assert!(vietnamese("khoẻ") > Some(0));
    }
}
