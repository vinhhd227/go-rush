//! PowerShell in a new Windows Terminal window: the typed command writes a file

use std::fs;
use std::process::Command;
use std::time::Duration;

use crate::{close, pump, wait_for, window_titled, Report, Target};

const TITLE: &str = "GoRushTerminalCheck";

pub fn check(delay: Duration, report: &mut Report) -> Result<(), String> {
    let output = std::env::temp_dir().join("gorush-terminal-check.txt");
    let _ = fs::remove_file(&output);
    Command::new("wt.exe")
        .args(["-w", "new", "new-tab", "--title", TITLE])
        .args([
            "--suppressApplicationTitle",
            "pwsh",
            "-NoProfile",
            "-NoExit",
        ])
        .arg("-Command")
        .arg(format!("$o = '{}'", output.display()))
        .spawn()
        .map_err(|error| format!("mở Windows Terminal: {error}"))?;
    let window = wait_for(|| window_titled(TITLE)).ok_or("không thấy cửa sổ Windows Terminal")?;
    pump(Duration::from_secs(4));

    let target = Target::focus(window, delay)?;
    let typed = target.type_keys(&format!("'{}' > $o\n", crate::KEYS));
    let text = wait_for(|| {
        fs::read_to_string(&output)
            .ok()
            .filter(|text| !text.is_empty())
    });
    report.compare(
        "câu Telex trong PowerShell",
        text.unwrap_or_default().trim_end_matches(['\r', '\n']),
        crate::TEXT,
    );
    typed?;
    // Restored from "ẽit" by the Enter key
    target.type_keys("exit\n")?;
    let closed = wait_for(|| window_titled(TITLE).is_none().then_some(())).is_some();
    report.compare(
        "lệnh exit",
        if closed { "đã đóng" } else { "còn mở" },
        "đã đóng",
    );
    if !closed {
        close(window);
    }
    let _ = fs::remove_file(&output);
    Ok(())
}
