"""Gõ từng ca vào một ô GTK và so với kết quả cần có. `<` là Backspace, `~` là Ctrl+Space."""

import re
import subprocess
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk  # noqa: E402

TOOL = sys.argv[1]
XDOTOOL_KEYS = {"<": "BackSpace", "~": "ctrl+space"}
WTYPE_KEYS = {"<": ["-k", "BackSpace"], "~": ["-M", "ctrl", "-k", "space", "-m", "ctrl"]}
WAITS = [40, 10]
SENTENCE = "ngayf mai chungs ta sex ddi hocj tieengs vieetj owr truwowngf "
CASES = [
    ("tieengs vieetj ", "tiếng việt "),
    ("DDaay laf Gox Rush ", "Đây là Gõ Rush "),
    ("hoaf, nguyeenx.", "hoà, nguyễn."),
    ("expect queue ", "expect queue "),
    ("vieetjk<", "việt"),
    ("hoa <f ", "hoà "),
    ("vieet nam <<<<<j ", "việt "),
    ("ko, ko ", "không, không "),
    ("reset < as ", "rết á "),
    ("test1 12 ", "test1 12 "),
    ("~tieengs ~tieengs ", "tieengs tiếng "),
    (SENTENCE, "ngày mai chúng ta sẽ đi học tiếng việt ở trường "),
]

entry = Gtk.Entry()
window = Gtk.Window(title="typing")
window.set_default_size(700, 80)
window.add(entry)
shown = ""


def wait(milliseconds):
    loop = GLib.MainLoop()
    GLib.timeout_add(milliseconds, loop.quit)
    loop.run()


def run(command):
    process = subprocess.Popen(command)
    while process.poll() is None:
        wait(10)
    if process.returncode:
        sys.exit(f"{command}: lỗi {process.returncode}")


def press(keys, delay):
    pieces = [piece for piece in re.split("([<~])", keys) if piece]
    if TOOL == "wtype":
        # Một lần gọi cho cả ca: mỗi lần gọi là một bàn phím mới, app cần chút thời gian để nhận ra
        command = ["wtype", "-s", "200", "-d", str(delay)]
        for piece in pieces:
            command += WTYPE_KEYS.get(piece, [piece])
            command += ["-s", str(delay)]
        run(command)
        return
    for piece in pieces:
        if piece in XDOTOOL_KEYS:
            run(["xdotool", "key", XDOTOOL_KEYS[piece]])
        else:
            run(["xdotool", "type", "--delay", str(delay), piece])
        wait(delay)

def follow_preedit(_entry, text):
    global shown
    shown = text


entry.connect("preedit-changed", follow_preedit)
window.show_all()
wait(1500)
entry.grab_focus()
wait(500)

wrong = 0


def check(keys, expected, delay, name=""):
    global shown, wrong
    press(keys, delay)
    wait(300)
    text = entry.get_text() + shown
    good = text == expected
    wrong += not good
    print("ok " if good else "SAI", f"{delay:>2} ms  {name}{keys!r} -> {text!r}")
    if not good:
        print(f"           cần {expected!r}")
    entry.set_text("")
    # Sang ô khác rồi quay lại: từ đang gõ phải được quên
    window.set_focus(None)
    shown = ""
    entry.grab_focus()
    wait(100)


for delay in WAITS:
    for keys, expected in CASES:
        check(keys, expected, delay)

window.set_focus(None)
entry.set_visibility(False)
entry.set_input_purpose(Gtk.InputPurpose.PASSWORD)
entry.grab_focus()
wait(300)
check("password1 tieengs", "password1 tieengs", 40, "ô mật khẩu: ")

print(f"{wrong} chỗ sai")
sys.exit(wrong > 0)
