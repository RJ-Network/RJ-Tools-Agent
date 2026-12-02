# Helpers for ONE window (the app under test). Prints one JSON line.
#   grid-win.ps1 -Mode shot  -ProcessId N -Out file.png -Probes "name:x,y,w,h;..."   (x,y,w,h in client physical px; counts reddish pixels)
#   grid-win.ps1 -Mode wheel -ProcessId N -X sx -Y sy -Delta d                         (real mouse wheel at screen px; refuses if another window is under the cursor)
#   grid-win.ps1 -Mode front -ProcessId N                                             (keep the window on top)
param([string]$Mode, [int]$ProcessId, [string]$Out, [string]$Probes = '', [int]$X = 0, [int]$Y = 0, [int]$Delta = 0)
Add-Type -AssemblyName System.Drawing
Add-Type -Name W -Namespace S -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, int data, IntPtr extra);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder t, int n);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder t, int n);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
[StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
'@
[S.W]::SetProcessDPIAware() | Out-Null
$h = (Get-Process -Id $ProcessId).MainWindowHandle
if ($Mode -eq 'front') {
  [S.W]::ShowWindow($h, 9) | Out-Null
  [S.W]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0043) | Out-Null  # HWND_TOPMOST, no move/size, show
  '{"ok":true}'; return
}
if ($Mode -eq 'wheel') {
  [S.W]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0053) | Out-Null  # topmost again, no activation: other topmost windows may have come forward
  Start-Sleep -Milliseconds 150
  $p = New-Object S.W+POINT; $p.X = $X; $p.Y = $Y
  $hit = [S.W]::GetAncestor([S.W]::WindowFromPoint($p), 2)
  if ($hit -ne $h) {
    $t = New-Object System.Text.StringBuilder 100; $k = New-Object System.Text.StringBuilder 100
    [S.W]::GetWindowText($hit, $t, 100) | Out-Null; [S.W]::GetClassName($hit, $k, 100) | Out-Null
    @{ ok = $false; why = 'another window is under the cursor'; hit = "$hit"; main = "$h"; title = $t.ToString(); class = $k.ToString(); x = $X; y = $Y } | ConvertTo-Json -Compress; return
  }
  [S.W]::SetCursorPos($X, $Y) | Out-Null
  Start-Sleep -Milliseconds 60
  [S.W]::mouse_event(0x0800, 0, 0, $Delta, [IntPtr]::Zero)
  '{"ok":true}'; return
}
$r = New-Object S.W+RECT; [S.W]::GetWindowRect($h, [ref]$r) | Out-Null
$c = New-Object S.W+RECT; [S.W]::GetClientRect($h, [ref]$c) | Out-Null
$o = New-Object S.W+POINT; [S.W]::ClientToScreen($h, [ref]$o) | Out-Null
$ox = $o.X - $r.L; $oy = $o.Y - $r.T
$bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
$g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
[S.W]::PrintWindow($h, $dc, 2) | Out-Null
$g.ReleaseHdc($dc); $g.Dispose()
$counts = [ordered]@{}
foreach ($probe in ($Probes -split ';' | Where-Object { $_ })) {
  $name, $nums = $probe -split ':'
  $x0, $y0, $w, $hh = [int[]]($nums -split ',')
  $red = 0; $total = 0
  for ($yy = $y0; $yy -lt $y0 + $hh; $yy += 2) { for ($xx = $x0; $xx -lt $x0 + $w; $xx += 2) {
    $px = $bmp.GetPixel($ox + $xx, $oy + $yy); $total++
    if ($px.R -ge 214 -and $px.R -le 232 -and $px.G -le 12 -and $px.B -le 12) { $red++ }
  } }
  $counts[$name] = @($red, $total)
}
if ($Out) { $bmp.Save($Out) }
$bmp.Dispose()
@{ ok = $true; client = @($c.R, $c.B); origin = @($o.X, $o.Y); counts = $counts } | ConvertTo-Json -Compress -Depth 4
