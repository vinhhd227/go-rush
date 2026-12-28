# Takes screenshots of every settings page, dark and light, into target/checks.
# Run from the root of the repository with PowerShell 7. Leaves the Gõ Rush in use alone.
$ErrorActionPreference = 'Stop'
$dir = "$PWD\target\checks"; New-Item -ItemType Directory -Force $dir | Out-Null
$ThemeFile = "$dir\theme.txt"
$env:GORUSH_TEST_THEME = $ThemeFile
cargo build --release -p gorush-windows --target-dir target/theme-test
Remove-Item Env:GORUSH_TEST_THEME
if ($LASTEXITCODE) { throw 'Build failed' }
$Exe = "$PWD\target\theme-test\release\GoRush.exe"
 Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rt,B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
}
"@
[void][T]::SetProcessDPIAware(); $z = [IntPtr]::Zero
Set-Content -Encoding utf8NoBOM "$dir\theme-settings.toml" "shortcuts = [{ trigger = `"dc`", text = `"được`" }]`n[apps]`n`"Code.exe`" = false"
$env:GORUSH_SETTINGS = "$dir\theme-settings.toml"
foreach ($theme in 'dark','light') {
  Set-Content $ThemeFile $(if ($theme -eq 'dark') { 'light' } else { 'dark' })   # start in the other one: also tests the change
  $p = Start-Process $Exe -ArgumentList '--settings' -PassThru; Start-Sleep 2
  $w = [T]::FindWindowW('#32770', 'Cài đặt Gõ Rush'); if ($w -eq $z) { "no window, exited $($p.HasExited)"; continue }
  Set-Content $ThemeFile $theme; [void][T]::SendMessageW($w, 0x1A, $z, $z); Start-Sleep -Milliseconds 400
  $shots = @(); for ($i = 0; $i -lt 6; $i++) { [void][T]::SendMessageW([T]::GetDlgItem($w, 202), 0x1330, [IntPtr]$i, $z); Start-Sleep -Milliseconds 350
    $r = New-Object T+R; [void][T]::GetWindowRect($w, [ref]$r); $b = [Drawing.Bitmap]::new($r.Rt-$r.L, $r.B-$r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [void][T]::PrintWindow($w, $dc, 2); $g.ReleaseHdc($dc); $g.Dispose(); $shots += $b }
  [void][T]::SendMessageW($w, 0x10, $z, $z); [void]$p.WaitForExit(3000)
  $cw = $shots[0].Width; $ch = $shots[0].Height; $s = [Drawing.Bitmap]::new($cw*3+40, $ch*2+30); $g = [Drawing.Graphics]::FromImage($s); $g.Clear([Drawing.Color]::Gray)
  for ($i = 0; $i -lt 6; $i++) { $g.DrawImage($shots[$i], 10+($i%3)*($cw+10), 10+[math]::Floor($i/3)*($ch+10), $cw, $ch) }; $g.Dispose(); $s.Save("$dir\theme-$theme.png"); "$theme ${cw}x$ch"
}
Remove-Item Env:GORUSH_SETTINGS, "$dir\theme-settings.toml"
