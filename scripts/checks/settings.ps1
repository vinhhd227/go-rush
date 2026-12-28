# Clicks through the settings window and checks what is saved; screenshots go to target/checks.
# Run from the root of the repository with PowerShell 7. Leaves the Gõ Rush in use alone.
param([string]$Exe = "$PWD\target\release\GoRush.exe")
$dir = "$PWD\target\checks"; New-Item -ItemType Directory -Force $dir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class U {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rt,B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SetText(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, P p, IntPtr l);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  public static IntPtr Item(IntPtr top, int id) { IntPtr f = IntPtr.Zero; EnumChildWindows(top, (h, l) => { if (GetDlgCtrlID(h) == id) { f = h; return false; } return true; }, IntPtr.Zero); return f; }
}
'@
[void][U]::SetProcessDPIAware()
$file = "$dir\settings.toml"
Set-Content -Encoding utf8NoBOM $file @'
shortcuts = [{ trigger = "dc", text = "được" }, { trigger = "ko", text = "không" }]
[apps]
"Code.exe" = false
"Zalo.exe" = true
'@
$env:GORUSH_SETTINGS = $file
$p = Start-Process $Exe -ArgumentList '--settings' -PassThru
Start-Sleep 2
$title = 'Cài đặt Gõ Rush'
$w = [U]::FindWindowW('#32770', $title)
if ($w -eq [IntPtr]::Zero) { "NO WINDOW; exited: $($p.HasExited)"; return }
$p.Refresh(); "dpi $([U]::GetDpiForWindow($w)); private MB $([math]::Round($p.PrivateMemorySize64/1MB,1))"
function Send($id, $msg, $wp = 0, $lp = 0) { [U]::SendMessageW([U]::Item($w, $id), $msg, [IntPtr]$wp, [IntPtr]$lp).ToInt64() }
function Click($id) { [void](Send $id 0xF5); Start-Sleep -Milliseconds 150 }
function Text($id) { $b = [Text.StringBuilder]::new(512); [void][U]::ReadText([U]::Item($w, $id), 0xD, [IntPtr]512, $b); $b.ToString() }
function Put($id, $t) { [void][U]::SetText([U]::Item($w, $id), 0xC, [IntPtr]::Zero, $t) }
function Saved($pattern) { [IO.File]::ReadAllText($file) -match $pattern }
function Check($name, $ok) { "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $name" }
$shots = @()
function Shot($name) {
    $r = New-Object U+R; [void][U]::GetWindowRect($w, [ref]$r)
    $b = [Drawing.Bitmap]::new($r.Rt - $r.L, $r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b)
    $dc = $g.GetHdc(); [void][U]::PrintWindow($w, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose(); $script:shots += $b
}
function Tab($i) { [void](Send 202 0x1330 $i); Start-Sleep -Milliseconds 200 }
function On($id) { (Send $id 0xF0) -eq 1 }
function Enabled($id) { [U]::IsWindowEnabled([U]::Item($w, $id)) }
function Press($id, $key) { [void](Send $id 0x100 $key 1); [void](Send $id 0x101 $key 1); Start-Sleep -Milliseconds 100 }
for ($i = 0; $i -lt 6; $i++) { Tab $i; Start-Sleep -Milliseconds 200; Shot $i }
Tab 0
Check 'defaults shown' ((On 300) -and -not (On 301) -and (On 302) -and -not (On 303) -and (On 201))
Click 301; Check 'VNI chosen and saved' ((On 301) -and -not (On 300) -and (Saved 'method = "vni"'))
Check 'Telex options disabled with VNI' (-not (Enabled 604) -and -not (Enabled 605))
Click 300; Check 'back to Telex' ((On 300) -and (Saved 'method = "telex"') -and (Enabled 604))
Click 303; Check 'old tone saved' ((On 303) -and -not (On 302) -and (Saved 'modern_tone = false'))
Check 'update checks on at first' (On 308); Click 308; Check 'update checks off saved' (Saved 'check_updates = false')
Click 306; Check 'check box saves' (Saved 'capitalize_sentences = true')
Tab 3; Check 'take back on at first' (On 610); Click 610; Check 'take back saved' (Saved 'backspace_takes_back = false')
Tab 4; Check 'findings listed' ((Text 900) -match 'Gõ Rush: Đang chạy' -and (Text 900) -match 'Bộ gõ khác' -and (Text 900) -match 'Bàn phím Windows'); $script:findings = Text 900
Click 901; Check 'checks again' ((Text 203) -match 'Đã kiểm tra lại')
Add-Type -AssemblyName System.Windows.Forms
$busy = $false; try { $d = [Windows.Forms.Clipboard]::GetDataObject(); $formats = @(if ($d) { $d.GetFormats() }) } catch { $busy = $true }
if (-not $busy -and ($formats.Count -eq 0 -or [Windows.Forms.Clipboard]::ContainsText())) { $keep = Get-Clipboard -Raw; Click 902; $script:copied = Get-Clipboard -Raw; if ($keep) { Set-Clipboard $keep } else { [Windows.Forms.Clipboard]::Clear() }; Check 'report copied, nothing private' ($copied -match 'Gõ Rush 0\.1\.0' -and $copied -match 'Windows 11' -and $copied -notmatch 'Zalo|Code\.exe|\bdc\b|\bko\b') } else { 'skip the clipboard holds something else' }
Tab 3; Click 600; Check 'dependent box disabled' (-not (Enabled 601)); Click 600; Check 'dependent box enabled' (Enabled 601)
Tab 1; Put 402 'KO'; Check 'known trigger: save' ((Text 404) -eq 'Lưu')
Put 402 'vn'; Check 'new trigger: add' ((Text 404) -eq 'Thêm')
Put 403 'Việt Nam'; Click 404
Check 'shortcut added' ((Saved 'vn') -and (Saved 'Việt Nam') -and (Send 405 0x1004) -eq 3)
Check 'fields emptied' (((Text 402) + (Text 403)) -eq '')
Put 402 'a b'; Put 403 'x'; Click 404; Check 'space in trigger refused' ((Send 405 0x1004) -eq 3); Put 402 ''; Put 403 ''
Press 405 0x24; Press 405 0x23
Check 'selected row goes to the fields' ((Text 402) -eq 'vn' -and (Text 403) -eq 'Việt Nam' -and (Enabled 406)); Shot 'selected'
Press 405 0x2E; Check 'Delete removes it, text kept' ((Send 405 0x1004) -eq 2 -and -not (Saved 'vn') -and (Text 403) -eq 'Việt Nam')
Click 404; Check 'one click adds it again' (Saved 'Việt Nam')
Tab 2; Press 501 0x24; Press 501 0x23; Click 503; Check 'app switched to English' (Saved '"?Zalo\.exe"? = false'); Press 501 0x2E; Check 'app forgotten' (-not (Saved 'Zalo'))
Tab 3; Check 'sent keys off at first' (-not (On 609)); Click 609; Check 'sent keys saved' (Saved 'accept_sent_keys = true')
Tab 3; Click 606
Check 'reset saves and offers undo' ((Saved 'modern_tone = true') -and (Text 204) -eq 'Hoàn tác' -and [U]::IsWindowVisible([U]::Item($w, 204))); Shot 'reset'
Click 204; Check 'undo reset' ((Saved 'modern_tone = false') -and -not [U]::IsWindowVisible([U]::Item($w, 204)))
$t = [IO.File]::ReadAllText($file); [IO.File]::WriteAllText($file, $t.Replace('vietnamese = true', 'vietnamese = false').Replace('method = "telex"', 'method = "vni"')); Start-Sleep -Milliseconds 600
Check 'follows a file edited by hand' (-not (On 201) -and (On 301))
[IO.File]::WriteAllText($file, 'method = '); Start-Sleep -Milliseconds 600; Check 'tells about a broken file' ((Text 203) -match 'sai cú pháp'); Shot 'broken'
[IO.File]::WriteAllText($file, $t); Start-Sleep -Milliseconds 600; Check 'fine again' (((Text 203) -notmatch 'sai cú pháp') -and (On 300))
$again = Start-Process $Exe -ArgumentList '--settings' -PassThru; Check 'second window not opened' ($again.WaitForExit(4000))
[void][U]::SendMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Check 'closes' ($p.WaitForExit(4000)); "exit code $($p.ExitCode)"
Remove-Item Env:GORUSH_SETTINGS; Remove-Item $file

$cw = $shots[0].Width; $ch = $shots[0].Height
$sheet = [Drawing.Bitmap]::new($cw * 3 + 40, $ch * 3 + 40); $g = [Drawing.Graphics]::FromImage($sheet); $g.Clear([Drawing.Color]::Gray)
for ($i = 0; $i -lt $shots.Count; $i++) { $g.DrawImage($shots[$i], 10 + ($i % 3) * ($cw + 10), 10 + [math]::Floor($i / 3) * ($ch + 10), $cw, $ch) }
$sheet.Save("$dir\settings.png"); $g.Dispose(); "window ${cw}x${ch}"

$findings; '-----'; $copied
