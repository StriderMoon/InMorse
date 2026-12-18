Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public class WinDemo {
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
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, int data, UIntPtr extra);

    public static IntPtr FindMain(uint pid) {
        IntPtr best = IntPtr.Zero;
        long bestArea = 0;
        EnumWindows((h, l) => {
            uint wpid; GetWindowThreadProcessId(h, out wpid);
            if (wpid != pid) return true;
            if (!IsWindowVisible(h)) return true;
            var t = new StringBuilder(256); GetWindowText(h, t, 256);
            if (!t.ToString().Contains("Binary Morse")) return true;
            RECT r; GetWindowRect(h, out r);
            long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
            if (area > bestArea) { bestArea = area; best = h; }
            return true;
        }, IntPtr.Zero);
        return best;
    }
    public static void Focus(IntPtr h) {
        ShowWindow(h, 9);
        SetWindowPos(h, (IntPtr)(-1), 0, 0, 0, 0, 0x0003);
        SetWindowPos(h, (IntPtr)(-2), 0, 0, 0, 0, 0x0003);
        SetForegroundWindow(h);
        Thread.Sleep(700);
    }
    public static string Capture(IntPtr h, string path) {
        RECT r;
        GetWindowRect(h, out r);
        int w = r.Right - r.Left;
        int hh = r.Bottom - r.Top;
        if (w <= 0 || hh <= 0) return "bad rect";
        using (Bitmap bmp = new Bitmap(w, hh)) {
            using (Graphics g = Graphics.FromImage(bmp)) {
                IntPtr hdc = g.GetHdc();
                bool ok = PrintWindow(h, hdc, 2);
                g.ReleaseHdc(hdc);
                bmp.Save(path, ImageFormat.Png);
                return string.Format("captured {0}x{1} ok={2}", w, hh, ok);
            }
        }
    }
    public static void MoveCenter(IntPtr h) {
        RECT r; GetWindowRect(h, out r);
        SetCursorPos(r.Left + (r.Right - r.Left) / 2 - 120, r.Top + (r.Bottom - r.Top) / 2);
        Thread.Sleep(200);
    }
    public static void ScrollDown(int notches) {
        for (int i = 0; i < notches; i++) {
            mouse_event(0x0800, 0, 0, -120, UIntPtr.Zero);
            Thread.Sleep(25);
        }
        Thread.Sleep(400);
    }
}
"@

function Run-Demo([string]$kind, [string]$outFile) {
    $env:BM_DEMO_PAD = $kind
    $p = Start-Process -FilePath 'D:\files\target\debug\binary-morse.exe' -PassThru
    Start-Sleep -Seconds 3
    $h = [WinDemo]::FindMain([uint32]$p.Id)
    $msg = "$kind main=$h"
    if ($h -ne [IntPtr]::Zero) {
        [WinDemo]::Focus($h)
        [WinDemo]::MoveCenter($h)
        [WinDemo]::ScrollDown(30)
        [WinDemo]::ScrollDown(30)
        [WinDemo]::ScrollDown(30)
        $msg += "`n" + [WinDemo]::Capture($h, $outFile)
    }
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Milliseconds 500
    return $msg
}

$log = ''
$log += Run-Demo 'xbox' 'D:\files\preview_pad_xbox.png' + "`n"
$log += Run-Demo 'ps' 'D:\files\preview_pad_ps.png' + "`n"
$log += Run-Demo 'switch' 'D:\files\preview_pad_switch.png' + "`n"
Remove-Item Env:\BM_DEMO_PAD -ErrorAction SilentlyContinue
Set-Content 'D:\files\status.txt' $log
