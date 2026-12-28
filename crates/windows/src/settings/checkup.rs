//! What can keep typing from working on this computer, and a report to send along with a problem.
//! Neither ever holds anything that was typed, nor the shortcuts, nor names of apps.

use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::ptr::{copy_nonoverlapping, null_mut};

use gorush_app::{Method, Settings};
use windows_sys::Win32::Foundation::{CloseHandle, GlobalFree, HWND};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_NULL,
};

use super::system;
use crate::{other_ime, wide};

pub struct Finding {
    pub fine: bool,
    /// What was looked at
    pub about: &'static str,
    /// How it is, and what to do about it
    pub result: String,
}

fn finding(fine: bool, about: &'static str, result: impl Into<String>) -> Finding {
    Finding {
        fine,
        about,
        result: result.into(),
    }
}

pub fn look(file: &Path) -> Vec<Finding> {
    let typing = system::typing_window();
    let settings = Settings::load(file);
    let mut findings = vec![match typing {
        None => finding(false, "Gõ Rush", "Đang tắt. Bấm Mở Gõ Rush ở dưới"),
        Some(window) if !answers(window) => finding(
            false,
            "Gõ Rush",
            "Đang chạy nhưng không phản hồi. Hãy thoát rồi mở lại",
        ),
        Some(_) => finding(true, "Gõ Rush", "Đang chạy"),
    }];
    if let Some(settings) = &settings {
        findings.push(if settings.vietnamese {
            finding(true, "Tiếng Việt", "Đang bật")
        } else {
            finding(false, "Tiếng Việt", "Đang tắt. Bật ở trang Cơ bản")
        });
    }
    findings.push(match (&settings, file.exists()) {
        (None, true) => finding(
            false,
            "Tệp cài đặt",
            "Sai cú pháp. Bấm Mở tệp cài đặt ở trang Nâng cao để sửa",
        ),
        _ => finding(true, "Tệp cài đặt", "Đọc được"),
    });
    let others = other_ime::running();
    findings.push(if others.is_empty() {
        finding(true, "Bộ gõ khác", "Không thấy bộ gõ nào đang chạy cùng")
    } else {
        let names = others.join(", ");
        finding(
            false,
            "Bộ gõ khác",
            format!("{names} đang chạy, dễ làm sai chữ. Hãy thoát bớt một bộ gõ"),
        )
    });
    findings.push(if has_vietnamese_layout() {
        finding(
            false,
            "Bàn phím Windows",
            "Có bàn phím tiếng Việt, đang chọn nó thì gõ số ra chữ. Hãy dùng ENG",
        )
    } else {
        finding(
            true,
            "Bàn phím Windows",
            "Không có bàn phím tiếng Việt trùng",
        )
    });
    if let Some(window) = typing {
        findings.push(match elevated(window) {
            Some(true) => finding(true, "Quyền quản trị", "Có, gõ được trong mọi ứng dụng"),
            // As it should be: nothing to repair
            _ => finding(
                true,
                "Quyền quản trị",
                "Không, nên không gõ được trong ứng dụng chạy bằng quyền quản trị",
            ),
        });
    }
    findings
}

/// For a bug report
pub fn report(findings: &[Finding], settings: &Settings) -> String {
    let on = |on: bool| if on { "bật" } else { "tắt" };
    let mut report = format!(
        "Gõ Rush {}\n{}\n\nKiểm tra máy\n",
        env!("CARGO_PKG_VERSION"),
        windows_version()
    );
    for Finding {
        fine,
        about,
        result,
    } in findings
    {
        let mark = if *fine { "ổn" } else { "CẦN XEM" };
        let _ = writeln!(report, "- [{mark}] {about}: {result}");
    }
    let method = match settings.method {
        Method::Telex => "Telex",
        Method::Vni => "VNI",
    };
    let tone = if settings.modern_tone { "mới" } else { "cũ" };
    let _ = write!(
        report,
        "\nCài đặt\n- Kiểu gõ: {method}; đặt dấu kiểu {tone}; phím chuyển: {}\n",
        settings.hotkey.name()
    );
    for (name, value) in [
        ("Kiểm tra chính tả", settings.check_spelling),
        ("Tự trả lại từ tiếng Anh", settings.restore_english),
        ("Backspace lấy lại chữ", settings.backspace_takes_back),
        ("Phụ âm đầu z, w, j, f", settings.foreign_consonants),
        ("Esc trả lại phím đã gõ", settings.esc_restores_keys),
        ("Gõ w ra ư", settings.w_types_u_horn),
        ("Gõ [ ra ơ, ] ra ư", settings.brackets_type_vowels),
        ("Tự viết hoa đầu câu", settings.capitalize_sentences),
        ("Gõ tắt", settings.expand_shortcuts),
        ("Gõ tắt khi gõ tiếng Anh", settings.shortcuts_in_english),
        ("Nhớ theo ứng dụng", settings.remember_apps),
        ("Nhận phím từ chương trình khác", settings.accept_sent_keys),
    ] {
        let _ = writeln!(report, "- {name}: {}", on(value));
    }
    // Only how many: what they say is nobody's business
    let _ = writeln!(
        report,
        "- Số chữ tắt: {}; số ứng dụng đã nhớ: {}",
        settings.shortcuts.len(),
        settings.apps.len()
    );
    report
}

/// The hooks run on the thread of this window, so they are stuck if it is
fn answers(window: HWND) -> bool {
    let mut result = 0;
    // SAFETY: `result` outlives the call; a stale handle only makes it fail
    unsafe { SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 1000, &mut result) != 0 }
}

/// Windows' own Vietnamese layouts type ă â ê ô with the number row
fn has_vietnamese_layout() -> bool {
    let mut layouts = [null_mut(); 32];
    // SAFETY: the length passed is the buffer's
    let count = unsafe { GetKeyboardLayoutList(layouts.len() as i32, layouts.as_mut_ptr()) };
    layouts[..count.clamp(0, 32) as usize]
        .iter()
        .any(|&layout| is_vietnamese_layout(layout as usize))
}

/// The high word is the layout itself, the low one only the language it is listed under
fn is_vietnamese_layout(handle: usize) -> bool {
    (handle >> 16) & 0xffff == 0x042a
}

/// `None` when Windows won't tell
fn elevated(window: HWND) -> Option<bool> {
    // SAFETY: the buffers outlive the calls, and every handle is closed once
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, &mut id);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let mut token = null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0;
        CloseHandle(process);
        if !opened {
            return None;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0;
        let told = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        ) != 0;
        CloseHandle(token);
        told.then_some(elevation.TokenIsElevated != 0)
    }
}

fn windows_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |name| system::machine_text(KEY, name).unwrap_or_default();
    let build = text("CurrentBuildNumber");
    // The product name there still says 10 on Windows 11
    let name = if build.parse().is_ok_and(|build: u32| build >= 22000) {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let update = system::machine_number(KEY, "UBR").unwrap_or_default();
    format!(
        "{name} {} (bản dựng {build}.{update})",
        text("DisplayVersion")
    )
}

pub fn copy(owner: HWND, text: &str) -> io::Result<()> {
    let text = wide(&text.replace('\n', "\r\n"));
    // SAFETY: the memory is as long as the text, and belongs to Windows once SetClipboardData
    // has taken it
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(text.as_slice()));
        if memory.is_null() {
            return Err(io::Error::last_os_error());
        }
        let target = GlobalLock(memory);
        copy_nonoverlapping(text.as_ptr(), target.cast(), text.len());
        GlobalUnlock(memory);
        if OpenClipboard(owner) == 0 {
            GlobalFree(memory);
            return Err(io::Error::other("ứng dụng khác đang giữ bộ nhớ tạm"));
        }
        EmptyClipboard();
        let taken = !SetClipboardData(CF_UNICODETEXT as u32, memory).is_null();
        let error = io::Error::last_os_error();
        CloseClipboard();
        if taken {
            Ok(())
        } else {
            GlobalFree(memory);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gorush_app::Shortcut;

    #[test]
    fn the_report_keeps_private_things_out() {
        let mut settings = Settings {
            shortcuts: vec![Shortcut::new("stk", "0123456789").unwrap()],
            ..Settings::default()
        };
        settings.apps.insert("BiMat.exe".to_owned(), true);
        let findings = [finding(false, "Bộ gõ khác", "UniKey đang chạy")];
        let report = report(&findings, &settings);
        for private in ["stk", "0123456789", "BiMat"] {
            assert!(!report.contains(private), "{private}");
        }
        for expected in [
            env!("CARGO_PKG_VERSION"),
            "[CẦN XEM] Bộ gõ khác: UniKey đang chạy",
            "Kiểu gõ: Telex",
            "Số chữ tắt: 1; số ứng dụng đã nhớ: 1",
        ] {
            assert!(report.contains(expected), "{expected}\n{report}");
        }
        assert!(windows_version().starts_with("Windows 1"));
    }

    #[test]
    fn only_layouts_that_type_vietnamese() {
        assert!(is_vietnamese_layout(0x042a_042a));
        // The US layout, listed under Vietnamese
        assert!(!is_vietnamese_layout(0x0409_042a));
        assert!(!is_vietnamese_layout(0x0409_0409));
    }
}
