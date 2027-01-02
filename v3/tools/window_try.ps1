# The part of window_try.sh that Windows needs: bring the window to the front, press Ctrl+1 to Ctrl+5, take a picture each time.
param([string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public class W { [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); public struct R { public int Left, Top, Right, Bottom; } }'
$p = Get-Process ClashRektBot | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { Write-Output '::error::no window'; exit 1 }
[void][W]::ShowWindow($p.MainWindowHandle, 5)
[void][W]::SetForegroundWindow($p.MainWindowHandle)
Start-Sleep -Milliseconds 700
$s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$r = New-Object W+R
[void][W]::GetWindowRect($p.MainWindowHandle, [ref]$r)
$text = "window: $($r.Left),$($r.Top) to $($r.Right),$($r.Bottom) on $($s.Width) x $($s.Height)"
Write-Output $text
# the invisible edge of a window is 8 px wide
if ($r.Left -lt -8 -or $r.Top -lt 0 -or $r.Right -gt $s.Width + 8 -or $r.Bottom -gt $s.Height) { Write-Output "::error::the window does not fit on the screen, $text"; exit 1 }
foreach ($n in 1..5) {
  [System.Windows.Forms.SendKeys]::SendWait("^$n")
  Start-Sleep -Milliseconds 1500
  $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
  $b.Save((Join-Path $Out "page$n.png"))
}
