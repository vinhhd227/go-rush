//! Looks for the shortest waits that lose nothing: types the same sentence many times with each,
//! on an idle machine and on one where every core is busy

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::browser::{Browser, TITLE};
use crate::{close, pump, wait_for, window_titled, Target, KEYS, TEXT};

const ROUNDS: usize = 5;

/// Milliseconds after a Backspace, before the text and after a character. The last are those in
/// use when this was written.
const TERMINAL_PACES: &[[u64; 3]] = &[[0, 0, 0], [1, 2, 1], [2, 6, 2], [4, 12, 4], [8, 25, 8]];
const WEB_PACES: &[[u64; 3]] = &[[0, 0, 0], [1, 2, 1], [2, 4, 2], [3, 8, 3]];

/// Keeps every core busy while it lives
struct Load(Arc<AtomicBool>);

impl Load {
    fn new(busy: bool) -> Self {
        let running = Arc::new(AtomicBool::new(busy));
        let cores = std::thread::available_parallelism().map_or(4, usize::from);
        for _ in 0..cores {
            let running = running.clone();
            std::thread::spawn(move || while running.load(Relaxed) {});
        }
        Self(running)
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.0.store(false, Relaxed);
    }
}

/// `type_and_read` types the sentence `ROUNDS` times and returns everything the app has then
fn try_paces(
    name: &str,
    paces: &[[u64; 3]],
    pace_file: &Path,
    mut type_and_read: impl FnMut() -> Result<String, String>,
) -> Result<(), String> {
    for (busy, state) in [(false, "rảnh"), (true, "tải ")] {
        for pace in paces {
            let waits = pace.map(|n| n.to_string()).join(" ");
            fs::write(pace_file, &waits).map_err(|e| e.to_string())?;
            let text = {
                let _load = Load::new(busy);
                type_and_read()?
            };
            let right = text.matches(TEXT).count();
            println!("{name:<14} {state} {waits:<8} đúng {right}/{ROUNDS}");
            if right < ROUNDS {
                println!("      {text:?}");
            }
        }
    }
    Ok(())
}

/// `only`: one of the shells
pub fn terminal(only: Option<&str>, pace_file: &Path, delay: Duration) -> Result<(), String> {
    let output = std::env::temp_dir().join("gorush-tune.txt");
    let out = output.display();
    let rc = std::env::temp_dir().join("gorush-tune.bashrc");
    // Bash wants /c/Users/... and doesn't take UTF-8 from the keyboard by itself
    let unix = out.to_string().replacen(':', "", 1).replace('\\', "/");
    fs::write(&rc, format!("export LANG=C.UTF-8\nO='/{unix}'\nPS1='$ '\n"))
        .map_err(|e| e.to_string())?;
    let powershell = format!("$o = '{out}'");
    let cmd = format!("set O={out}&chcp 65001>nul");
    let rc_path = rc.display().to_string();
    let shells: [(&str, &[&str], String); 3] = [
        (
            "PowerShell",
            &["pwsh", "-NoProfile", "-NoExit", "-Command", &powershell],
            format!("'{KEYS}' >> $o\n"),
        ),
        ("cmd", &["cmd", "/k", &cmd], format!("echo {KEYS}>>%O%\n")),
        (
            "Bash",
            &[
                r"C:\Program Files\Git\bin\bash.exe",
                "--rcfile",
                &rc_path,
                "-i",
            ],
            format!("echo '{KEYS}' >> $O\n"),
        ),
    ];
    for (name, command, line) in shells {
        if only.is_some_and(|only| only != name) {
            continue;
        }
        let title = format!("GoRushTune {name}");
        Command::new("wt.exe")
            .args(["-w", "new", "new-tab", "--title", &title])
            .arg("--suppressApplicationTitle")
            .args(command)
            .spawn()
            .map_err(|error| format!("mở Windows Terminal: {error}"))?;
        let window = wait_for(|| window_titled(&title)).ok_or(format!("không thấy {name}"))?;
        pump(Duration::from_secs(4));
        let result = Target::focus(window, delay).and_then(|target| {
            try_paces(name, TERMINAL_PACES, pace_file, || {
                let _ = fs::remove_file(&output);
                for _ in 0..ROUNDS {
                    target.type_keys(&line)?;
                    pump(Duration::from_millis(200));
                }
                Ok(settled(|| fs::read_to_string(&output).unwrap_or_default()))
            })
        });
        close(window);
        pump(Duration::from_secs(1));
        result?;
    }
    let _ = fs::remove_file(&output);
    let _ = fs::remove_file(&rc);
    Ok(())
}

/// Waits until the text has stopped changing
fn settled(mut read: impl FnMut() -> String) -> String {
    let mut text = read();
    let mut quiet = 0;
    while quiet < 8 {
        pump(Duration::from_millis(150));
        let now = read();
        quiet = if now == text { quiet + 1 } else { 0 };
        text = now;
    }
    text
}

/// What the page should show, and what the user has typed into it
#[derive(Default)]
struct Page {
    epoch: usize,
    field: &'static str,
    ready: bool,
    text: String,
}

/// Asks what to show several times a second, and tells what is in the field
const SCRIPT: &str = r#"<!doctype html><meta charset=utf-8><title>GoRushBrowserCheck</title>
<style>body{margin:0} body>*{position:fixed;inset:0;width:100%;height:100%;box-sizing:border-box}</style>
<body><script>
let epoch = 0, read = () => '';
async function showMonaco() {
    if (!window.monaco) {
        const base = 'https://cdn.jsdelivr.net/npm/monaco-editor@0.52.2/min/vs';
        await new Promise(done => {
            const script = document.createElement('script');
            script.src = base + '/loader.js';
            script.onload = done;
            document.head.append(script);
        });
        require.config({ paths: { vs: base } });
        await new Promise(done => require(['vs/editor/editor.main'], done));
    }
    const place = document.createElement('div');
    document.body.replaceChildren(place);
    const editor = window.monaco.editor.create(place, { value: '', language: 'plaintext' });
    editor.focus();
    read = () => editor.getValue();
}
async function show(field) {
    if (field == 'monaco') return showMonaco();
    const place = document.createElement(field == 'rich' ? 'div' : 'textarea');
    if (field == 'rich') place.contentEditable = true;
    // A page that takes its time with every key
    if (field == 'slow') place.onkeydown = place.oninput = () => {
        const end = performance.now() + 15;
        while (performance.now() < end);
    };
    document.body.replaceChildren(place);
    place.focus();
    read = () => (place.value ?? place.innerText).replaceAll('\u00a0', ' ');
}
async function sync() {
    const answer = await fetch('/sync', { method: 'POST', body: epoch + '\n' + read() });
    const [next, field] = (await answer.text()).split(' ');
    if (+next != epoch) {
        await show(field);
        epoch = +next;
    }
    setTimeout(sync, 100);
}
sync();
</script>"#;

/// `only`: one kind of field
pub fn browser(
    name: &str,
    only: Option<&str>,
    pace_file: &Path,
    delay: Duration,
) -> Result<(), String> {
    assert!(SCRIPT.contains(TITLE));
    let server = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = server.local_addr().map_err(|e| e.to_string())?.port();
    let page = Arc::new(Mutex::new(Page::default()));
    let shared = page.clone();
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let page = shared.clone();
            std::thread::spawn(move || answer(stream, &page));
        }
    });

    let browser = Browser::open(name, port)?;
    let target = Target::focus(browser.window, delay)?;
    target.click_middle()?;
    for field in ["plain", "rich", "slow", "monaco"] {
        if only.is_some_and(|only| only != field) {
            continue;
        }
        try_paces(&format!("{name} {field}"), WEB_PACES, pace_file, || {
            {
                let mut page = page.lock().unwrap();
                page.epoch += 1;
                page.field = field;
                page.ready = false;
            }
            wait_for(|| page.lock().unwrap().ready.then_some(())).ok_or("trang không phản hồi")?;
            pump(Duration::from_millis(300));
            for _ in 0..ROUNDS {
                target.type_keys(KEYS)?;
            }
            Ok(settled(|| page.lock().unwrap().text.clone()))
        })?;
    }
    Ok(())
}

fn answer(stream: TcpStream, page: &Mutex<Page>) -> Option<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().ok()?;
        }
    }
    let reply = if first.starts_with("POST") {
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        let body = String::from_utf8(body).ok()?;
        let (epoch, text) = body.split_once('\n')?;
        let mut page = page.lock().unwrap();
        if epoch.parse() == Ok(page.epoch) {
            page.ready = true;
            page.text = text.to_owned();
        }
        format!("{} {}", page.epoch, page.field)
    } else {
        SCRIPT.to_owned()
    };
    write!(
        reader.get_mut(),
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{reply}",
        reply.len()
    )
    .ok()
}
