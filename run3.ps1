Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class WinEnum {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    public static IntPtr MainHandle;
    public static string Describe(uint pid) {
        StringBuilder sb = new StringBuilder();
        long bestArea = 0;
        MainHandle = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint wpid; GetWindowThreadProcessId(h, out wpid);
            if (wpid == pid) {
                var t = new StringBuilder(256); GetWindowText(h, t, 256);
                RECT r; GetWindowRect(h, out r);
                bool vis = IsWindowVisible(h);
                sb.AppendLine(string.Format("h={0} title='{1}' vis={2} rect={3},{4} {5}x{6}", h, t, vis, r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top));
                long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
                if (vis && t.ToString().Contains("Binary Morse") && area > bestArea) { bestArea = area; MainHandle = h; }
            }
            return true;
        }, IntPtr.Zero);
        return sb.ToString();
    }
}
"@
$p = Start-Process -FilePath 'D:\files\target\debug\binary-morse.exe' -PassThru
Start-Sleep -Seconds 3
$desc = [WinEnum]::Describe([uint32]$p.Id)
$h = [WinEnum]::MainHandle
$info = "pid=$($p.Id) main=$h`n$desc"
if ($h -ne [IntPtr]::Zero) {
    [WinEnum]::ShowWindow($h, 9) | Out-Null
    [WinEnum]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0003) | Out-Null
    [WinEnum]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0003) | Out-Null
    [WinEnum]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 1200
    $r = New-Object WinEnum+RECT
    [WinEnum]::GetWindowRect($h, [ref]$r) | Out-Null
    $w = $r.Right - $r.Left
    $hh = $r.Bottom - $r.Top
    if ($w -gt 0 -and $hh -gt 0) {
        $bmp = New-Object System.Drawing.Bitmap($w, $hh)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $hdc = $g.GetHdc()
        $ok = [WinEnum]::PrintWindow($h, $hdc, 2)
        $g.ReleaseHdc($hdc)
        $bmp.Save('D:\files\preview_app.png', [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose()
        $bmp.Dispose()
        $info += "`ncaptured $($w)x$($hh) printwindow=$ok"
    } else {
        $info += "`nbad rect ${w}x${hh}"
    }
}
Set-Content 'D:\files\status.txt' $info
Stop-Process -Id $p.Id -Force
