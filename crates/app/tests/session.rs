mod field;

use field::{typed, Field, CTRL, NONE, SHIFT};
use gorush_app::{keys, Hotkey, KeyPress, Method, Modifiers, Reaction, Settings, Shortcut};

#[test]
fn telex_and_vni() {
    assert_eq!(
        typed(
            Method::Telex,
            "Tieengs Vieetj cos daaus raats ddepj, gox nhanh. "
        ),
        "Tiếng Việt có dấu rất đẹp, gõ nhanh. "
    );
    assert_eq!(typed(Method::Vni, "Tie61ng Vie65t "), "Tiếng Việt ");
}

#[test]
fn punctuation_ends_the_word() {
    assert_eq!(typed(Method::Telex, "xin,chaof"), "xin,chào");
    assert_eq!(typed(Method::Telex, "as.f"), "á.f");
}

#[test]
fn restored_english_word_keeps_the_key_that_ended_it() {
    assert_eq!(typed(Method::Telex, "expect "), "expect ");
    assert_eq!(typed(Method::Telex, "expect,"), "expect,");
    assert_eq!(typed(Method::Telex, "expect\n"), "expect\n");
    assert_eq!(typed(Method::Telex, "expect\t"), "expect\t");
}

#[test]
fn shift_and_caps_lock() {
    assert_eq!(typed(Method::Telex, "AS as"), "Á á");
    let mut field = Field::new(Method::Telex);
    field.caps_lock = true;
    assert_eq!(field.type_keys("as AS").text, "Á á");
}

#[test]
fn backspace_returns_to_the_previous_word() {
    assert_eq!(typed(Method::Telex, "hoa <f"), "hoà");
    assert_eq!(typed(Method::Telex, "vieetj<<"), "vi");
}

#[test]
fn shortcuts_are_not_vietnamese_input() {
    let mut field = Field::new(Method::Telex);
    field.type_keys("a");
    field.press(keys::S, CTRL, "");
    assert_eq!(field.type_keys("s").text, "as");
}

#[test]
fn moving_the_caret_starts_a_new_word() {
    let mut field = Field::new(Method::Telex);
    field.type_keys("a");
    field.press(keys::LEFT, Modifiers::default(), "");
    assert_eq!(field.type_keys("s").text, "as");

    let mut field = Field::new(Method::Telex);
    field.type_keys("a");
    let home = KeyPress {
        key: None,
        mods: Modifiers::default(),
        caps_lock: false,
    };
    assert_eq!(field.session.key_down(home), Reaction::Pass);
    assert_eq!(field.type_keys("s").text, "as");
}

#[test]
fn hotkey_switches_with_exact_modifiers_only() {
    let mut field = Field::new(Method::Telex);
    field.press(keys::SPACE, CTRL, " ");
    assert!(!field.vietnamese());
    assert_eq!(field.type_keys("as").text, "as");

    let ctrl_shift = Modifiers {
        shift: true,
        ..CTRL
    };
    field.press(keys::SPACE, ctrl_shift, "");
    assert!(!field.vietnamese());

    field.press(keys::SPACE, CTRL, " ");
    assert!(field.vietnamese());
    assert_eq!(field.type_keys(" as").text, "as á");
}

#[test]
fn ctrl_shift_alone_is_a_hotkey() {
    let ctrl_shift = Modifiers {
        shift: true,
        ..CTRL
    };
    let mut field = Field::with(Settings {
        hotkey: Hotkey::CtrlShift,
        ..Settings::default()
    });
    assert!(field.hold(&[NONE, CTRL, ctrl_shift, CTRL, NONE]));
    assert!(field.hold(&[NONE, SHIFT, ctrl_shift, SHIFT, NONE]));
    // The key repeats while held
    assert!(field.hold(&[NONE, CTRL, ctrl_shift, ctrl_shift, SHIFT, NONE]));

    assert!(!field.hold(&[NONE, CTRL, NONE, SHIFT, NONE]));
    let with_alt = Modifiers {
        alt: true,
        ..ctrl_shift
    };
    assert!(!field.hold(&[NONE, CTRL, ctrl_shift, with_alt, ctrl_shift, CTRL, NONE]));

    // Ctrl+Shift+T, and Ctrl+Shift+click
    field.hold(&[NONE, CTRL, ctrl_shift]);
    field.press(keys::T, ctrl_shift, "");
    assert!(!field.hold(&[ctrl_shift, CTRL, NONE]));
    field.hold(&[NONE, CTRL, ctrl_shift]);
    field.session.clicked();
    assert!(!field.hold(&[ctrl_shift, CTRL, NONE]));

    // Ctrl+Space belongs to the app now
    field.press(keys::SPACE, CTRL, "");
    assert!(field.vietnamese());

    assert!(!Field::new(Method::Telex).hold(&[NONE, CTRL, ctrl_shift, CTRL, NONE]));
}

#[test]
fn alt_z_is_a_hotkey() {
    let mut field = Field::with(Settings {
        hotkey: Hotkey::AltZ,
        ..Settings::default()
    });
    let alt = Modifiers { alt: true, ..NONE };
    field.press(keys::Z, alt, "");
    assert!(!field.vietnamese());
}

/// What is on the screen before a space, after it, and after Backspace
fn around_space(settings: &Settings, word: &str) -> [String; 3] {
    let mut field = Field::with(settings.clone());
    ["", " ", "<"].map(|key| {
        let keys = if key.is_empty() { word } else { key };
        field.type_keys(keys).text.clone()
    })
}

fn with_shortcuts() -> Settings {
    Settings {
        shortcuts: [("ko", "không"), ("#hcm", "Thành phố Hồ Chí Minh")]
            .map(|(trigger, text)| Shortcut::new(trigger, text).unwrap())
            .to_vec(),
        ..Settings::default()
    }
}

#[test]
fn backspace_takes_back_what_a_space_changed() {
    let settings = with_shortcuts();
    for (word, changed) in [
        ("ko", "không "),
        ("a (Ko", "a (Không "),
        ("#hcm", "Thành phố Hồ Chí Minh "),
        ("reset", "reset "),
        ("Dust", "Dust "),
    ] {
        let [before, after, back] = around_space(&settings, word);
        assert_eq!(after, changed);
        assert_ne!(
            before,
            after.trim_end(),
            "{word} is not changed by the space"
        );
        assert_eq!(back, before);
        // Another space keeps it, and the next word is as usual
        let mut field = Field::with(settings.clone());
        field.type_keys(word).type_keys(" < as ko ");
        assert_eq!(field.text, format!("{before} á không "));
    }
}

#[test]
fn typing_goes_on_after_taking_back() {
    let typed = |input: &str| Field::with(with_shortcuts()).type_keys(input).text.clone();
    assert_eq!(typed("wore <s "), "wores ");
    assert_eq!(typed("reset <, "), "reset, ");
    assert_eq!(typed("ko <, "), "không, ");
    assert_eq!(typed("ko <n "), "kon ");
    assert_eq!(typed("ko <<o "), "không ");
    // Only right after the space
    assert_eq!(typed("ko a<<"), "không");
    // Nothing was changed, so the word is open again as before
    assert_eq!(typed("hoa <f "), "hoà ");
    assert_eq!(typed("tooi <<"), "tô");
}

#[test]
fn taking_back_ends_with_the_word() {
    let mut field = Field::with(with_shortcuts());
    field.type_keys("ko ");
    field.session.clicked();
    assert_eq!(field.type_keys("<").text, "không");

    let mut settings = with_shortcuts();
    settings.backspace_takes_back = false;
    assert_eq!(around_space(&settings, "ko")[2], "không");

    settings.backspace_takes_back = true;
    settings.vietnamese = false;
    settings.shortcuts_in_english = true;
    assert_eq!(around_space(&settings, "ko"), ["ko", "không ", "ko"]);
    assert_eq!(around_space(&settings, "expect")[2], "expect");
}

#[test]
fn every_changed_word_comes_back_as_it_was() {
    let words = include_str!("../../engine/data/en.txt")
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(word, _)| word));
    let (mut changed, mut wrong) = (0, Vec::new());
    for word in words.take(30_000) {
        let [before, after, back] = around_space(&Settings::default(), word);
        if after == format!("{before} ") {
            continue;
        }
        changed += 1;
        let on = Field::new(Method::Telex)
            .type_keys(&format!("{word} <, "))
            .text
            .clone();
        // As if there had been no space
        let without = Field::new(Method::Telex)
            .type_keys(&format!("{word}, "))
            .text
            .clone();
        if back != before || on != without {
            wrong.push(format!("{word}: {before:?} {after:?} {back:?} {on:?}"));
        }
    }
    assert!(changed > 500, "{changed}");
    let first = &wrong[..wrong.len().min(20)];
    assert!(
        wrong.is_empty(),
        "{} of {changed}:\n{}",
        wrong.len(),
        first.join("\n")
    );
}

#[test]
fn typing_options() {
    let typed = |change: fn(&mut Settings), input: &str| {
        let mut settings = Settings::default();
        change(&mut settings);
        Field::with(settings).type_keys(input).text.clone()
    };
    assert_eq!(typed(|_| {}, "tw hoaf ][ "), "tư hoà ][ ");
    assert_eq!(typed(|s| s.w_types_u_horn = false, "tw tuw "), "tw tư ");
    assert_eq!(typed(|s| s.modern_tone = false, "hoaf "), "hòa ");
    assert_eq!(typed(|s| s.brackets_type_vowels = true, "t] m["), "tư mơ");
    assert_eq!(typed(|s| s.restore_english = false, "her "), "hẻ ");
    assert_eq!(typed(|s| s.foreign_consonants = true, "zas "), "zá ");
    assert_eq!(typed(|s| s.capitalize_sentences = true, "a. b "), "a. B ");
    assert_eq!(typed(|_| {}, "ceef "), "ceef ");
    assert_eq!(typed(|s| s.check_spelling = false, "ceef "), "cề ");
    let esc = typed(|s| s.esc_restores_keys = true, "vieetj\u{1b}");
    assert_eq!(esc, "vieetj\u{1b}");
}

#[test]
fn shortcuts_expand_at_the_end_of_a_word() {
    let mut field = Field::with(Settings {
        shortcuts: vec![
            Shortcut::new("ko", "không").unwrap(),
            Shortcut::new("->", "→").unwrap(),
        ],
        ..Settings::default()
    });
    assert_eq!(field.type_keys("ko Ko, ").text, "không Không, ");
    assert_eq!(field.type_keys("a ->").text, "không Không, a →");
}

#[test]
fn shortcuts_can_work_in_english_or_not_at_all() {
    let typed = |change: fn(&mut Settings), input: &str| {
        let mut settings = Settings {
            shortcuts: vec![Shortcut::new("ko", "không").unwrap()],
            ..Settings::default()
        };
        change(&mut settings);
        Field::with(settings).type_keys(input).text.clone()
    };
    assert_eq!(typed(|s| s.vietnamese = false, "ko as "), "ko as ");
    let english = |s: &mut Settings| {
        s.vietnamese = false;
        s.shortcuts_in_english = true;
    };
    assert_eq!(
        typed(english, "ko as ko, ko\nxko "),
        "không as không, không\nxko "
    );
    assert_eq!(typed(|s| s.expand_shortcuts = false, "ko as "), "ko á ");
}

#[test]
fn a_late_focus_report_does_not_break_the_word() {
    let mut field = Field::new(Method::Telex);
    field.type_keys("tung");
    field.session.focus_moved_in_window();
    assert_eq!(field.type_keys("f").text, "tùng");

    // A one-letter command that opened another field
    let mut field = Field::new(Method::Telex);
    field.type_keys("a");
    field.session.focus_moved_in_window();
    assert_eq!(field.type_keys("s").text, "as");
}

/// The engine used to pick one of several vowels at random
#[test]
fn the_same_keys_always_type_the_same() {
    for (keys, expected) in [
        ("nausea", "nausea"),
        ("hieuse", "hiếu"),
        ("muoiso", "muối"),
        ("khuaysa", "khuấy"),
        ("yeuse", "yếu"),
    ] {
        for _ in 0..20 {
            assert_eq!(typed(Method::Telex, keys), expected);
        }
    }
}

/// The same for any three vowels, a tone mark somewhere among them and one more vowel key
#[test]
fn any_three_vowels_always_type_the_same() {
    const VOWELS: [char; 6] = ['a', 'e', 'i', 'o', 'u', 'y'];
    let settings = Settings {
        check_spelling: false, // Nothing is held back
        ..Settings::default()
    };
    for number in 0..6 * 6 * 6 {
        let vowels = [number / 36, number / 6 % 6, number % 6].map(|index| VOWELS[index]);
        for (tone_after, last) in [1, 2, 3]
            .into_iter()
            .flat_map(|t| ['a', 'e', 'o'].map(|l| (t, l)))
        {
            let mut keys = String::from("h");
            for (index, vowel) in vowels.into_iter().enumerate() {
                keys.push(vowel);
                if index + 1 == tone_after {
                    keys.push('s');
                }
            }
            keys.push(last);
            let typed = || Field::with(settings.clone()).type_keys(&keys).text.clone();
            let first = typed();
            for _ in 0..5 {
                assert_eq!(typed(), first, "{keys}");
            }
        }
    }
}

#[test]
fn tone_key_before_the_rest_of_the_vowels() {
    for (input, expected) in [
        ("gifow gifo giso giro ", "giờ giò gió giỏ "),
        ("gixoo gijo girow, ", "giỗ giọ giở, "),
        ("husee hujee qusee tujee. ", "huế huệ quế tuệ. "),
        // English words that look a little alike
        ("gift girl first use user ", "gift girl first use user "),
    ] {
        assert_eq!(typed(Method::Telex, input), expected);
    }
}

#[test]
fn queue() {
    assert_eq!(
        typed(
            Method::Telex,
            "queue Queue, QUEUE. queues queued queueing\n"
        ),
        "queue Queue, QUEUE. queues queued queueing\n"
    );
    assert_eq!(typed(Method::Telex, "queuef queeuf "), "quều quều ");
}

/// Keys that spell an English word and also type a Vietnamese one: the more common one wins
#[test]
fn words_of_both_languages() {
    for (keys, expected) in [
        ("dust ", "dust "),
        ("Dust, dusts ", "Dust, dusts "),
        ("reset ", "reset "),
        ("keen ", "keen "),
        ("sax ", "sax "),
        ("usee ", "uế "),
        ("roon ", "rôn "),
        ("giro ", "giỏ "),
        // Backspace gives the other one
        ("dust <", "dút"),
        ("keen <", "kên"),
        ("sax < ", "sã "),
        // And these always type Vietnamese
        ("duts reets saxx ", "dút rết sax "),
    ] {
        assert_eq!(typed(Method::Telex, keys), expected, "{keys:?}");
    }
}

#[test]
fn english_words_whose_keys_type_no_vietnamese_word() {
    for keys in [
        "her or those, down ask post. major past says war yes\n",
        "uses posts buses basics museums ",
        "Her OR Down, dude ",
    ] {
        assert_eq!(typed(Method::Telex, keys), keys);
    }
    for (keys, expected) in [
        // Vietnamese words stay, also those that were missing from the dictionary
        ("as sex car this theme ", "á sẽ cả thí thêm "),
        ("trooix rawnj sonf Usc nguooi ", "trỗi rặn sòn Úc nguôi "),
        ("dd ddc ", "đ đc "),
        // The same key twice takes the mark away on purpose
        ("off torr herr ", "of tor her "),
        // Unless that leaves no word
        ("loss class discuss ", "loss class discuss "),
        ("Geoffrey diffusion mussic ", "Geoffrey diffusion music "),
        ("loaf oaf hoaf ", "loà oà hoà "),
        // Backspace gives the marks back
        ("her <", "hẻ"),
        ("down < ", "dơn "),
    ] {
        assert_eq!(typed(Method::Telex, keys), expected, "{keys:?}");
    }
    let free = Field::with(Settings {
        restore_english: false,
        ..Settings::default()
    })
    .type_keys("her ")
    .text
    .clone();
    assert_eq!(free, "hẻ ");
}

#[test]
fn words_of_both_languages_follow_the_words_before() {
    for keys in [
        "if this is the best one, there must be more of these ",
        "I have been to the last room ",
        "The old car is here. This was his ",
    ] {
        assert_eq!(typed(Method::Telex, keys), keys);
    }
    for (keys, expected) in [
        // Vietnamese before, or nothing at all
        ("ddang been ", "đang bên "),
        ("been this car ", "bên thí cả "),
        ("cos there ", "có thể "),
        // English words in a Vietnamese sentence
        ("team sex hopj ", "team sẽ họp "),
        ("file cos looxi ", "file có lỗi "),
        ("update last nuwxa ", "update lát nữa "),
        ("cute as ", "cute á "),
        // The words after a Vietnamese one don't count as English just because they could be
        ("em bus must ", "em bú mút "),
        // Words with no other keys stay after a Vietnamese one
        ("cuws how luwra, his huwngr ", "cứ hơ lửa, hí hửng "),
        ("lafm test. How ", "làm test. How "),
        // A Vietnamese word ends the English ones
        ("the best thoiw this ", "the best thơi thí "),
        // So does a new line
        ("the best\nthis ", "the best\nthí "),
        // Backspace gives the word back, and what follows is Vietnamese again
        ("the best this < this ", "the best thí thí "),
    ] {
        assert_eq!(typed(Method::Telex, keys), expected, "{keys:?}");
    }
}

#[test]
fn a_click_forgets_the_words_before() {
    let mut field = Field::with(Settings::default());
    field.type_keys("the best ");
    field.session.clicked();
    assert_eq!(field.type_keys("this ").text, "the best thí ");
}

/// The keys of a word, its marks where they belong and its tone last
fn keys_of(word: &str, method: Method) -> Option<String> {
    const LETTERS: [(&str, &str, &str); 13] = [
        ("aáàảãạ", "a", "a"),
        ("ăắằẳẵặ", "aw", "a8"),
        ("âấầẩẫậ", "aa", "a6"),
        ("eéèẻẽẹ", "e", "e"),
        ("êếềểễệ", "ee", "e6"),
        ("iíìỉĩị", "i", "i"),
        ("oóòỏõọ", "o", "o"),
        ("ôốồổỗộ", "oo", "o6"),
        ("ơớờởỡợ", "ow", "o7"),
        ("uúùủũụ", "u", "u"),
        ("ưứừửữự", "uw", "u7"),
        ("yýỳỷỹỵ", "y", "y"),
        ("đ", "dd", "d9"),
    ];
    let telex = method == Method::Telex;
    let (mut keys, mut tone) = (String::new(), None);
    for c in word.chars() {
        if c.is_ascii_lowercase() && !"aeiouy".contains(c) {
            keys.push(c);
            continue;
        }
        let (index, (_, in_telex, in_vni)) = LETTERS
            .into_iter()
            .find_map(|row| Some((row.0.chars().position(|l| l == c)?, row)))?;
        keys.push_str(if telex { in_telex } else { in_vni });
        if index > 0 {
            tone = (if telex { "sfrxj" } else { "12345" })
                .chars()
                .nth(index - 1);
        }
    }
    keys.extend(tone);
    Some(keys)
}

#[test]
fn every_vietnamese_word_can_be_typed() {
    let words: Vec<_> = include_str!("../../engine/data/vi.txt")
        .lines()
        .filter_map(|line| line.split_once(' '))
        // The rare ones include mistakes and give way to English
        .filter(|(word, count)| !word.is_ascii() && *count != "0")
        .map(|(word, _)| word)
        .collect();
    assert!(words.len() > 3500);
    for (method, allowed) in [(Method::Telex, 60), (Method::Vni, 25)] {
        let settings = |modern_tone| Settings {
            method,
            modern_tone,
            ..Settings::default()
        };
        let wrong: Vec<_> = words
            .iter()
            .filter_map(|word| {
                let keys = keys_of(word, method)? + " ";
                let typed = [true, false]
                    .map(|modern| Field::with(settings(modern)).type_keys(&keys).text.clone());
                let right = typed.iter().any(|typed| typed.trim_end() == *word);
                (!right).then(|| format!("{word} ({keys}→ {})", typed[0]))
            })
            .collect();
        assert!(
            wrong.len() <= allowed,
            "{} with {method:?}: {}",
            wrong.len(),
            wrong.join(", ")
        );
    }
}

#[test]
fn abbreviations_and_joined_words() {
    for (keys, expected) in [
        ("ddc ddt HDDND hddqt QDDND ", "đc đt HĐND hđqt QĐND "),
        ("Hmoong Leenin LEENIN ootoo ", "Hmông Lênin LÊNIN ôtô "),
        ("ddawks lawks Kroong ", "đắk lắk Krông "),
        ("HDD add UBND ", "HDD add UBND "),
        ("HDDND<<QT ", "HĐQT "),
    ] {
        assert_eq!(typed(Method::Telex, keys), expected, "{keys:?}");
    }
}
