# Click inside the RustDroidPull window by posting mouse messages to it: the real cursor does not move and no other app can receive the click. X/Y are window coordinates as seen in tools\shot.ps1 screenshots (title bar included). Usage: powershell -File tools\click.ps1 -X 708 -Y 251
param([Parameter(Mandatory)][int]$X, [Parameter(Mandatory)][int]$Y)
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class C {
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  public struct RECT { public int L, T, R, B; }
  public struct POINT { public int X, Y; }
}
"@
$h = [IntPtr](Get-Process RustDroidPull).MainWindowHandle
if ($h -eq [IntPtr]::Zero) { Write-Output "RustDroidPull window not found"; exit 1 }
$r = New-Object C+RECT; [C]::GetWindowRect($h, [ref]$r) | Out-Null
$o = New-Object C+POINT; [C]::ClientToScreen($h, [ref]$o) | Out-Null
$cx = $X - ($o.X - $r.L); $cy = $Y - ($o.Y - $r.T)
$lp = [IntPtr](($cy -shl 16) -bor ($cx -band 0xffff))
[C]::PostMessage($h, 0x0200, [IntPtr]0, $lp) | Out-Null   # WM_MOUSEMOVE
Start-Sleep -Milliseconds 80
[C]::PostMessage($h, 0x0201, [IntPtr]1, $lp) | Out-Null   # WM_LBUTTONDOWN
Start-Sleep -Milliseconds 60
[C]::PostMessage($h, 0x0202, [IntPtr]0, $lp) | Out-Null   # WM_LBUTTONUP
Write-Output "clicked client $cx,$cy"
