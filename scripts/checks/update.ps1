# Plays every case of an update against a server on this computer.
# Run from the root of the repository with PowerShell 7. Leaves the Gõ Rush in use alone.
$dir = "$PWD\target\checks"; New-Item -ItemType Directory -Force $dir | Out-Null
$env:GORUSH_TEST_RELEASES = 'http://localhost:8123/releases'
cargo build --release -p gorush-windows --target-dir target/update-test
Remove-Item Env:GORUSH_TEST_RELEASES
if ($LASTEXITCODE) { throw 'Build failed' }
$current = [regex]::Match((Get-Content -Raw crates/windows/Cargo.toml), '(?m)^version = "(.+)"').Groups[1].Value
$next = '99.0.0-beta.1'
$work = "$dir\update-test"
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$work\app", "$work\www", "$work\new", "$work\data" | Out-Null
$built = "$PWD\target\update-test\release\GoRush.exe"
$exe = "$work\app\GoRush.exe"
Copy-Item $built $exe
# The "new version": the same program, but not the same file
[IO.File]::WriteAllBytes("$work\new\GoRush.exe", [IO.File]::ReadAllBytes($built) + [byte[]]::new(512))
Set-Content "$work\new\README.txt" 'x'
Compress-Archive "$work\new\*" "$work\www\GoRush-$next-win-x64.zip"
$digest = (Get-FileHash "$work\www\GoRush-$next-win-x64.zip").Hash.ToLower()
$oldHash = (Get-FileHash $exe).Hash; $newHash = (Get-FileHash "$work\new\GoRush.exe").Hash

function Release($tag, $body, $digest) {
    @{ tag_name = $tag; body = $body; draft = $false; prerelease = $true; assets = @(@{ name = "GoRush-$($tag.Substring(1))-win-x64.zip"; browser_download_url = "http://localhost:8123/GoRush-$next-win-x64.zip"; digest = "sha256:$digest" }) }
}
$notes = "Cập nhật ngay trong app.`r`n`r`n## Có gì mới`r`n`r`n- **Tự kiểm tra bản mới** mỗi ngày, hỏi trước khi cập nhật`r`n- Tự theo dõi lại bàn phím khi Windows âm thầm ngắt`r`n- Nhấn rồi thả ``Ctrl`` để ngắt từ`r`n`r`n## Sửa lỗi`r`n`r`n- Gõ ``torr`` ra đúng ``tor```r`n- Gõ tắt chạy được sau dấu gạch nối và ngoặc"
function Serve($releases) { ConvertTo-Json -Depth 6 @($releases) | Set-Content -Encoding utf8NoBOM "$work\www\releases" }

$server = Start-Job -ArgumentList "$work\www" {
    param($www)
    $l = [Net.HttpListener]::new(); $l.Prefixes.Add('http://localhost:8123/'); $l.Start()
    while ($true) {
        $c = $l.GetContext(); $f = Join-Path $www $c.Request.Url.AbsolutePath.TrimStart('/')
        if (Test-Path $f -PathType Leaf) { $b = [IO.File]::ReadAllBytes($f); $c.Response.ContentLength64 = $b.Length; $c.Response.OutputStream.Write($b, 0, $b.Length) } else { $c.Response.StatusCode = 404 }
        $c.Response.Close()
    }
}
Start-Sleep 2

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class V {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rt,B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr ReadText(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder t, int n);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  public static string Title(IntPtr h) { var t = new StringBuilder(256); GetWindowTextW(h, t, 256); return t.ToString(); }
  // Windows only lets the program that sent the last input do this. The key means nothing.
  public static void ToFront(IntPtr h) { keybd_event(0xE8, 0, 0, IntPtr.Zero); keybd_event(0xE8, 0, 2, IntPtr.Zero); SetForegroundWindow(h); }
}
'@
[void][V]::SetProcessDPIAware()
$env:GORUSH_SETTINGS = "$work\data\settings.toml"
$script:shots = @()
$script:failed = 0
function Check($name, $ok) { if (-not $ok) { $script:failed++ }; "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $name" }
function Open($argument) { $script:p = Start-Process $exe -ArgumentList $argument -PassThru; for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 100; $script:w = [V]::FindWindowW('#32770', 'Cập nhật Gõ Rush'); if ($p.HasExited) { return }; if ($w -ne [IntPtr]::Zero -and (Text 800) -notmatch '^Đang kiểm tra|^$') { Start-Sleep -Milliseconds 200; return } } }
function Text($id) { $b = [Text.StringBuilder]::new(4096); [void][V]::ReadText([V]::GetDlgItem($w, $id), 0xD, [IntPtr]4096, $b); $b.ToString() }
function Visible($id) { [V]::IsWindowVisible([V]::GetDlgItem($w, $id)) }
function Click($id) { [void][V]::PostMessageW([V]::GetDlgItem($w, $id), 0xF5, [IntPtr]::Zero, [IntPtr]::Zero) }
function Shot { $r = New-Object V+R; [void][V]::GetWindowRect($w, [ref]$r); $b = [Drawing.Bitmap]::new($r.Rt - $r.L, $r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [void][V]::PrintWindow($w, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose(); $script:shots += $b }
function Close-It { Click 2; [void]$p.WaitForExit(3000) }
$running = @(Get-Process GoRush -ErrorAction SilentlyContinue | ForEach-Object Id)

Serve (Release "v$current" 'cũ' $digest); Open '--update'
Check 'up to date' ((Text 800) -match "bản mới nhất, $([regex]::Escape($current))" -and -not (Visible 804)); Shot; Close-It
Serve @((Release "v$next" $notes $digest), (Release "v$current" 'cũ' $digest))
Open '--update'
Check 'new version with its changes' ((Text 800) -match "Có bản $([regex]::Escape($next))" -and (Text 801) -match 'CÓ GÌ MỚI' -and (Text 801) -notmatch 'cũ'); Shot
Close-It; Check 'later: nothing replaced' ((Get-FileHash $exe).Hash -eq $oldHash)
$state = "$work\data\update.toml"
Open '--check-update'; Check 'automatic: quiet, asked today already' ($p.HasExited)
Set-Content $state 'last = 0'
# An app the user is typing in. A process of its own: what the app in front starts may take the keyboard.
Set-Content "$work\front.ps1" @"
Add-Type -AssemblyName System.Windows.Forms
[Windows.Forms.Application]::Run([Windows.Forms.Form]@{ Text = 'GoRushFront' })
"@
$typing = Start-Process pwsh -PassThru -ArgumentList '-NoProfile', '-File', "`"$work\front.ps1`"" -RedirectStandardError "$work\front.txt"
for ($i = 0; $i -lt 300; $i++) {
    Start-Sleep -Milliseconds 100
    $front = [V]::FindWindowW([NullString]::Value, 'GoRushFront')
    if ($front -eq [IntPtr]::Zero) { continue }
    if ([V]::GetForegroundWindow() -eq $front) { break }
    [V]::ToFront($front)
}
$there = $front -ne [IntPtr]::Zero -and [V]::GetForegroundWindow() -eq $front
Check 'another app is in front' $there
if (-not $there) { "     window $front, ended $($typing.HasExited), in front: $([V]::Title([V]::GetForegroundWindow()))"; Get-Content "$work\front.txt" }
Start-Sleep 1; Open '--check-update'
"     in front: $([V]::Title([V]::GetForegroundWindow()))"
Check 'automatic: shows the news without taking the keyboard' (-not $p.HasExited -and (Visible 804) -and [V]::GetForegroundWindow() -eq $front)
Stop-Process $typing
Click 803; [void]$p.WaitForExit(3000); Check 'skip is remembered' ((Get-Content -Raw $state) -match "skipped = `"$([regex]::Escape($next))`"")
(Get-Content -Raw $state) -replace 'last = \d+', 'last = 0' | Set-Content $state
Open '--check-update'; Check 'automatic: quiet about a skipped version' ($p.HasExited)
Open '--update'; Check 'asked for: shows a skipped version' (Visible 804); Close-It

Serve (Release "v$next" $notes ('0' * 64)); Open '--update'; Click 804; Start-Sleep 3
Check 'altered file refused' ((Text 800) -match 'không đúng bản gốc' -and (Get-FileHash $exe).Hash -eq $oldHash); Shot; Close-It
Remove-Item "$work\www\releases"; Open '--update'; Check 'server error told' ((Text 800) -match 'máy chủ trả lời 404'); Close-It

Serve (Release "v$next" $notes $digest); Open '--update'; Click 804; $done = $p.WaitForExit(15000)
Check 'installed and closed' ($done -and (Get-FileHash $exe).Hash -eq $newHash)
Check 'old version kept aside' ((Get-FileHash "$work\app\GoRush.old.exe" -ErrorAction SilentlyContinue).Hash -eq $oldHash)
Check 'nothing else left' (@(Get-ChildItem "$work\app").Count -eq 2 -and -not (Test-Path "$env:TEMP\GoRush-update-$($p.Id)"))
$after = @(Get-Process GoRush -ErrorAction SilentlyContinue | ForEach-Object Id)
Check 'the copy in use was left alone' ("$running" -eq "$after")
Open '--update'; Check 'the new exe runs' (-not $p.HasExited); if (-not $p.HasExited) { Close-It }

Get-CimInstance Win32_Process -Filter "ParentProcessId=$PID AND Name='pwsh.exe'" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }; Remove-Job $server -Force; Remove-Item Env:GORUSH_SETTINGS
$total = 40; foreach ($s in $shots) { $total += [int]$s.Width }; $sheet = [Drawing.Bitmap]::new([int]$total, [int]($shots[0].Height + 20)); $g = [Drawing.Graphics]::FromImage($sheet); $g.Clear([Drawing.Color]::Gray); $x = 10
foreach ($s in $shots) { $g.DrawImage($s, $x, 10, $s.Width, $s.Height); $x += $s.Width + 10 }
$sheet.Save("$dir\update.png"); $g.Dispose()
if ($failed) { exit 1 }
