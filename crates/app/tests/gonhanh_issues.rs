//! What users of Gõ Nhanh reported, typed key for key. The numbers are those of
//! https://github.com/khaphanspace/gonhanh.org/issues

mod field;

use field::{Field, CTRL, NONE, SHIFT};
use gorush_app::{keys, KeyPress, Method, Modifiers, Settings, Shortcut};

/// Types every case and lists all that went wrong, not only the first
fn check(settings: &Settings, cases: &[(u32, &str, &str)]) {
    let wrong: Vec<_> = cases
        .iter()
        .filter_map(|&(issue, input, expected)| {
            let typed = Field::with(settings.clone()).type_keys(input).text.clone();
            (typed != expected)
                .then(|| format!("#{issue}: {input:?} gives {typed:?}, not {expected:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn with(change: impl FnOnce(&mut Settings)) -> Settings {
    let mut settings = Settings::default();
    change(&mut settings);
    settings
}

#[test]
fn vietnamese_words() {
    check(
        &Settings::default(),
        &[
            (14, "dduowcj ", "được "),
            (48, "ddeso ", "đéo "),
            (74, "giuawx ", "giữa "),
            (88, "mauf ", "màu "),
            (99, "Tuowng ", "Tương "),
            (105, "nghieepj ", "nghiệp "),
            (110, "ddeens ", "đến "),
            (111, "sow mow ", "sơ mơ "),
            (122, "Wfm Wf ", "Ừm Ừ "),
            (124, "duocwjd ", "được "),
            (125, "ddoong ", "đông "),
            (127, "ddaau ", "đâu "),
            (136, "duodwjc ", "được "),
            (146, "tosm toms ", "tóm tóm "),
            (151, "muaw ", "mưa "),
            (154, "seeps ", "sếp "),
            (163, "beesp ", "bếp "),
            (169, "baso kyr ", "báo kỷ "),
            (182, "hieuer ", "hiểu "),
            (183, "neues xauas ", "nếu xấu "),
            (196, "thoio ", "thôi "),
            (200, "khoangr khoarng ", "khoảng khoảng "),
            (236, "uar oof ", "ủa ồ "),
            (243, "Quoiws ", "Quới "),
            (247, "DD ", "Đ "),
            (259, "xuatas xuatsa ", "xuất xuất "),
            (262, "bawngf thawngf banwgf ", "bằng thằng bằng "),
            (272, "tieenf ", "tiền "),
            (303, "caapj daaus ", "cập dấu "),
            (321, "phair ", "phải "),
            (333, "DDa ddos ", "Đa đó "),
            (340, "toorng ", "tổng "),
            (371, "vieejc ", "việc "),
            (384, "Huwng Muwngf Tuwng ", "Hưng Mừng Tưng "),
            (393, "Bawcs Kanj Hoongf Koong ", "Bắc Kạn Hồng Kông "),
            (400, "quets ", "quét "),
        ],
    );
    check(
        &with(|settings| settings.method = Method::Vni),
        &[
            (393, "Ba81c Kan5 Ho62ng Ko6ng ", "Bắc Kạn Hồng Kông "),
            (467, "cac1 ", "các "),
        ],
    );
}

#[test]
fn english_words() {
    check(
        &Settings::default(),
        &[
            (39, "new ", "new "),
            (44, "taiw ", "taiw "),
            (51, "deadline ", "deadline "),
            (115, "cursor ", "cursor "),
            (116, "await ", "await "),
            (131, "console ", "console "),
            (136, "coupon ", "coupon "),
            (145, "view ", "view "),
            (147, "respect ", "respect "),
            (162, "o2o ", "o2o "),
            (319, "datadog ", "datadog "),
            (402, "daydream ", "daydream "),
            (403, "OTR ", "OTR "),
            (355, "fomo ", "fomo "),
            // On purpose: what was typed is an English word, unlike "mos"
            (356, "moss ", "moss "),
            (404, "raycast ", "raycast "),
            (410, "useEffect ", "useEffect "),
        ],
    );
}

/// The mark key typed twice takes the mark away, and the word must stay like that after a space
#[test]
fn marks_taken_away() {
    check(
        &Settings::default(),
        &[
            (118, "IMSS usser ", "IMS user "),
            (142, "simss ", "sims "),
            (166, "DDD/MM/YYYY ", "DD/MM/YYYY "),
            (184, "errovn ", "erovn "),
            (193, "mussic ", "music "),
            (230, "Therere ", "There "),
            (246, "dataasuite ", "datasuite "),
            (252, "ww ", "w "),
            (296, "sess ", "ses "),
            (337, "bussiness ", "business "),
            (348, "momoo momoo. ", "momo momo. "),
            (367, "SATAA TETEE TOTOO MAMAA ", "SATA TETE TOTO MAMA "),
            (408, "~/ww/", "~/w/"),
            // As it is an English word
            (427, "assam ", "assam "),
            (430, "torr ", "tor "),
        ],
    );
}

#[test]
fn drawn_out_words() {
    check(
        &Settings::default(),
        &[
            (211, "asaaaa ", "áaaa "),
            (211, "nheseee ", "nhéee "),
            (211, "haraaa ", "hảaa "),
            (318, "mufaaa ", "mùaa "),
        ],
    );
}

#[test]
fn corrected_with_backspace() {
    check(
        &Settings::default(),
        &[
            (32, "ddoc <j", "đọc"),
            (98, "vieetj<<eetj ", "việt "),
            (197, "serv<", "ser"),
            (217, "eee<<ee", "ê"),
            (217, "Meee<<<Mee ", "Mê "),
            (294, "tar<rar ", "trả "),
        ],
    );
}

#[test]
fn options() {
    check(
        &with(|settings| settings.modern_tone = false),
        &[(64, "xosa hosa tusy tufy ", "xóa hóa túy tùy ")],
    );
    check(
        &with(|settings| settings.foreign_consonants = true),
        &[(232, "zij zux zowj ", "zị zũ zợ ")],
    );
    check(
        &with(|settings| settings.check_spelling = false),
        &[(359, "khphas qcaos ", "khphá qcáo ")],
    );
    check(
        &with(|settings| settings.capitalize_sentences = true),
        &[
            (185, "google.com ", "google.com "),
            (465, "ok. bao giowf", "ok. Bao giờ"),
            (465, "ok! bao giowf? ai\nba", "ok! Bao giờ? Ai\nBa"),
        ],
    );
}

fn shortcuts() -> Vec<Shortcut> {
    [
        ("ko", "không"),
        ("#hcm", "Thành phố Hồ Chí Minh"),
        ("rp", "Repu"),
        ("fa1", "một"),
        ("zz", "hai"),
        ("->", "→"),
    ]
    .map(|(trigger, text)| Shortcut::new(trigger, text).unwrap())
    .to_vec()
}

#[test]
fn shortcuts_in_vietnamese() {
    let long = "a".repeat(Shortcut::MAX_TEXT);
    let mut settings = with(|settings| settings.shortcuts = shortcuts());
    let more = Shortcut::new("dai", &long).unwrap();
    settings.shortcuts.push(more);
    check(
        &settings,
        &[
            (23, "zz ", "hai "),
            (86, "ko Ko KO ", "không Không KHÔNG "),
            (123, "->", "→"),
            (130, "ko ko ko ", "không không không "),
            (161, "fa1 ", "một "),
            (
                167,
                "ko, ko. ko? ko! ko: ",
                "không, không. không? không! không: ",
            ),
            (178, "dai ", &format!("{long} ")),
            (212, "ko <<<<<<ko ", "không "),
            (149, "149ko ", "149ko "),
            (380, "202605-rp ", "202605-Repu "),
            (380, "rp-202605 ", "Repu-202605 "),
            (380, "a (ko) [ko, ", "a (không) [không, "),
            (380, "#ko /ko a.ko ", "#ko /ko a.ko "),
            (382, "#hcn<m ", "Thành phố Hồ Chí Minh "),
            (
                383,
                "#hcm, #hcm.",
                "Thành phố Hồ Chí Minh, Thành phố Hồ Chí Minh.",
            ),
        ],
    );
}

#[test]
fn shortcuts_in_english() {
    check(
        &with(|settings| {
            settings.shortcuts = shortcuts();
            settings.vietnamese = false;
            settings.shortcuts_in_english = true;
        }),
        &[
            (129, "ko as ", "không as "),
            (
                383,
                "#hcm, #hcm.",
                "Thành phố Hồ Chí Minh, Thành phố Hồ Chí Minh.",
            ),
            (380, "202605-rp ", "202605-Repu "),
            (380, "a (ko) ", "a (không) "),
            (387, "#hcn<m ", "Thành phố Hồ Chí Minh "),
        ],
    );
}

/// #293, #298: Ctrl+Backspace takes the whole word, so the next one starts afresh
#[test]
fn word_deleted_with_ctrl_backspace() {
    let mut field = Field::new(Method::Vni);
    field.type_keys("dau61");
    field.press(keys::DELETE, CTRL, "");
    field.text.clear();
    assert_eq!(field.type_keys("dau61 ").text, "dấu ");
}

/// #251, #311: text selected with the keyboard and deleted must not come back
#[test]
fn selection_deleted() {
    for select_with in [SHIFT, NONE] {
        let mut field = Field::new(Method::Telex);
        field.type_keys("thuws");
        let home = KeyPress {
            key: None,
            mods: select_with,
            caps_lock: false,
        };
        field.session.key_down(home);
        field.text.clear();
        field.press(keys::DELETE, NONE, "");
        assert_eq!(field.type_keys(" em ").text, " em ");
    }
    let mut field = Field::new(Method::Telex);
    field.type_keys("em ");
    field.press(keys::A, CTRL, "");
    field.text.clear();
    field.press(keys::DELETE, NONE, "");
    assert_eq!(field.type_keys("em ").text, "em ");
}

/// #150, #360: Ctrl pressed alone ends the word without typing anything
#[test]
fn ctrl_alone_ends_the_word() {
    let typed = |before: &str, after: &str| {
        let mut field = Field::with(with(|settings| settings.shortcuts = shortcuts()));
        field.type_keys(before);
        assert!(!field.hold(&[NONE, CTRL, CTRL, NONE]));
        field.type_keys(after).text.clone()
    };
    assert_eq!(typed("za", "lor"), "zalỏ");
    assert_eq!(typed("kh", "phas "), "khphá ");
    assert_eq!(typed("ko", " "), "ko ");

    // Not when it was part of a shortcut
    let ctrl_shift = Modifiers {
        shift: true,
        ..CTRL
    };
    let mut field = Field::new(Method::Telex);
    field.type_keys("a");
    field.hold(&[NONE, CTRL, ctrl_shift, CTRL, NONE]);
    assert_eq!(field.type_keys("s").text, "á");
}
