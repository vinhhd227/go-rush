//! What users of other Vietnamese input methods reported, typed key for key: OpenKey, EVKey, VKey,
//! xkey, VietTelex, Ngó Sen, Funput, goxkey, VietType, ibus-bamboo and fcitx5-lotus. The numbers are
//! those of the issues on GitHub.

mod field;

use field::Field;
use gorush_app::{Method, Settings, Shortcut};

/// Types every case and lists all that went wrong, not only the first
fn check(change: impl FnOnce(&mut Settings), cases: &[(&str, &str, &str)]) {
    let mut settings = Settings::default();
    change(&mut settings);
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|&(issue, input, expected)| {
            let typed = Field::with(settings.clone()).type_keys(input).text.clone();
            (typed != expected)
                .then(|| format!("{issue}: {input:?} gives {typed:?}, not {expected:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn vni(settings: &mut Settings) {
    settings.method = Method::Vni;
}

fn shortcuts(settings: &mut Settings, list: &[(&str, &str)]) {
    settings.shortcuts = list
        .iter()
        .map(|(trigger, text)| Shortcut::new(trigger, text).unwrap())
        .collect();
}

#[test]
fn a_slip_is_taken_back() {
    check(
        |_| {},
        &[
            ("OpenKey#162", "vieetjk<", "việt"),
            ("OpenKey#162", "khoongm< ", "không "),
            ("OpenKey#162", "nguwowifg< ", "người "),
            ("OpenKey#162", "ddawngjk<<g ", "đặng "),
            ("OpenKey#70", "thichsk<<h ", "thích "),
            // English letters stay as they are
            ("-", "first<", "firs"),
            ("-", "expect<<", "expe"),
            ("-", "test1<", "test"),
            // Each Backspace used to repeat all the ones before it
            ("-", "internationalizationfsx<<<<<<<<<<<<<<<<<<<<", "int"),
        ],
    );
    check(vni, &[("OpenKey#162", "vie65tk< ", "việt ")]);
}

#[test]
fn going_back_several_words() {
    check(
        |_| {},
        &[
            ("OpenKey#43", "vieet nam <<<<<j ", "việt "),
            ("VietType#30", "co daaus <<<<<s ", "có "),
            ("goxkey#22", "hoa ddep <<<<<f ", "hoà "),
            ("-", "Xin chaof, tooi <<<<<<<,ban ", "Xin chà,ban "),
            // Also over a word that the space had changed
            ("-", "hoa reset <<<<<f ", "hoà "),
        ],
    );
    check(vni, &[("OpenKey#43", "the nao <<<<<6 ", "thê ")]);
    check(
        |settings| {
            shortcuts(
                settings,
                &[("ko", "không"), ("ng", "người"), ("vt", "việt")],
            )
        },
        &[
            ("gonhanh#329", "one two <<<<<ng ", "oneng "),
            ("-", "(ko, ko <<<<<<<ko ", "(khôko "),
            ("-", "vt a<<<< ", "vi "),
        ],
    );
}

#[test]
fn a_reopened_word_says_nothing_about_the_next() {
    check(
        |_| {},
        &[
            ("VietType#27", "the <e ", "thê "),
            ("VietType#27", "be <es ", "bế "),
            ("VietType#27", "on < car ", "on cả "),
        ],
    );
}

#[test]
fn abbreviations() {
    check(
        |_| {},
        &[
            (
                "OpenKey#48",
                "QDD NDD-CP 15/2020/NDD-CP ",
                "QĐ NĐ-CP 15/2020/NĐ-CP ",
            ),
            ("OpenKey#48", "HDDLDD 50kdd ", "HĐLĐ 50kđ "),
            ("fcitx5-lotus#641", "ddag ddcu ", "đag đcu "),
            ("fcitx5-lotus#672", "UWCLN ", "ƯCLN "),
            (
                "xkey#299",
                "HDD HDDs DDR4 add odd TDD ",
                "HDD HDDs DDR4 add odd TDD ",
            ),
            ("-", "ddi ddos ddaay ddeens ddr ", "đi đó đây đến đr "),
            ("-", "resettlement Waals ", "resettlement Waals "),
        ],
    );
    check(
        vni,
        &[
            (
                "VietType#16",
                "d9c SD9T HD9ND D9HQG QD9 ",
                "đc SĐT HĐND ĐHQG QĐ ",
            ),
            ("bamboo-core#6", "Le6nin o6to6 U7CLN ", "Lênin ôtô ƯCLN "),
        ],
    );
}

#[test]
fn names_and_borrowed_words() {
    check(
        |_| {},
        &[
            (
                "VietTelex#102",
                "Pheeroo Phanxicoo Phaoloo Teereesa ",
                "Phêrô Phanxicô Phaolô Têrêsa ",
            ),
            (
                "bamboo-core#6",
                "Mnoong Proong Pawh Xtieeng ",
                "Mnông Prông Păh Xtiêng ",
            ),
            (
                "-",
                "ddoola nitow pianoo ioots kiloogam ",
                "đôla nitơ pianô iốt kilôgam ",
            ),
            (
                "VietTelex#138",
                "KieenTV PhuwowngTH HungfNV ",
                "KiênTV PhươngTH HùngNV ",
            ),
            (
                "VietTelex#138",
                "MaxID TaxID userDB hasTV ",
                "MaxID TaxID userDB hasTV ",
            ),
        ],
    );
    check(
        vni,
        &[("VietTelex#138", "Kie6nTV Hu2ngNV ", "KiênTV HùngNV ")],
    );
}

#[test]
fn drawn_out_words() {
    check(
        |_| {},
        &[
            (
                "OpenKey#312",
                "chuwaa roofii thooiii ",
                "chưaa rồii thôiii ",
            ),
            (
                "fcitx5-lotus#472",
                "owiii trowfiii khoongggg nafooo ",
                "ơiii trờiii khôngggg nàooo ",
            ),
        ],
    );
    check(vni, &[("OpenKey#344", "tho6iii ", "thôiii ")]);
}

#[test]
fn a_third_vowel_takes_the_mark_away() {
    check(
        |_| {},
        &[
            (
                "xkey#208",
                "pooor dooor boook goood ",
                "poor door book good ",
            ),
            (
                "xkey#208",
                "speeed weeek sweeet threee ",
                "speed week sweet three ",
            ),
            ("ngosen#959", "booots roooms looop ", "boots rooms loop "),
        ],
    );
}

#[test]
fn a_wrong_tone_is_corrected() {
    check(
        |_| {},
        &[
            ("ngosen#615", "dduoxwcj vieetfj ", "được việt "),
            ("Funput#682", "cacfs hocfj ", "các học "),
            (
                "-",
                "error mirror cursor first burst rotors rafts ",
                "error mirror cursor first burst rotors rafts ",
            ),
        ],
    );
    check(
        vni,
        &[("VKey#117", "d9uo37c5 vie6t25 ca2c1 ", "được việt các ")],
    );
}

#[test]
fn english_words_with_digits() {
    check(
        |_| {},
        &[
            (
                "goxkey#158",
                "test1 user1 list1 w3 office365 ",
                "test1 user1 list1 w3 office365 ",
            ),
            (
                "-",
                "nhaf1 lowps10 quaanj1 thangs12 ",
                "nhà1 lớp10 quận1 tháng12 ",
            ),
        ],
    );
    // The digit typed twice is just that digit
    check(vni, &[("goxkey#116", "hi11 E2200 ", "hi1 E200 ")]);
}

#[test]
fn functions_and_commands() {
    check(
        |_| {},
        &[
            (
                "VKey#188",
                "MAX(A COS(A ROW(A IFS(A list(a ",
                "MAX(A COS(A ROW(A IFS(A list(a ",
            ),
            ("VKey#188", "vieen(gv) cos(a) ", "viên(gv) có(a) "),
            ("ngosen#769", "/cost /list --host ", "/cost /list --host "),
            ("-", "vaf/hoawcj ", "và/hoặc "),
        ],
    );
}

#[test]
fn brackets_do_not_erase_the_word() {
    check(
        |settings| settings.brackets_type_vowels = true,
        &[
            ("gonhanh#159", "t] m[ ng][if ", "tư mơ người "),
            (
                "gonhanh#159",
                "[ok] list[int] google[1] ",
                "[ok] list[int] google[1] ",
            ),
        ],
    );
}

#[test]
fn capitals() {
    check(
        |settings| settings.capitalize_sentences = true,
        &[
            ("gonhanh#274", "ok. nha<<<mai ", "ok. Mai "),
            // The capital was not wanted
            ("-", "ok. i<iPhone ", "ok. iPhone "),
        ],
    );
    check(
        |settings| shortcuts(settings, &[("vn", "Việt Nam"), ("ko", "không")]),
        &[("ibus-bamboo#411", "VN KO Ko ", "Việt Nam KHÔNG Không ")],
    );
    let mut field = Field::with(Settings {
        capitalize_sentences: true,
        ..Settings::default()
    });
    field.type_keys("a\n");
    // The editor moves the focus to the new paragraph: fcitx5-lotus#597
    field.session.focus_moved_in_window();
    assert_eq!(field.type_keys("ban ").text, "a\nBan ");
}
