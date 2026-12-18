Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public class WinTest2 {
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
        if (w <= 0 || hh <= 0) return string.Format("bad rect {0}x{1}", w, hh);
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
    public static void Wheel(int notches) {
        for (int i = 0; i < Math.Abs(notches); i++) {
            mouse_event(0x0800, 0, 0, notches > 0 ? -120 : 120, UIntPtr.Zero);
            Thread.Sleep(30);
        }
        Thread.Sleep(300);
    }
    public static void RightDown() { mouse_event(0x0008, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(150); }
    public static void RightUp() { mouse_event(0x0010, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(150); }
}
"@
$p = Start-Process -FilePath 'D:\files\target\debug\binary-morse.exe' -PassThru
Start-Sleep -Seconds 3
$h = [WinTest2]::FindMain([uint32]$p.Id)
$log = "main=$h"
if ($h -ne [IntPtr]::Zero) {
    [WinTest2]::Focus($h)
    [WinTest2]::MoveCenter($h)
    [WinTest2]::Wheel(40)
    $log += "`n" + [WinTest2]::Capture($h, 'D:\files\preview_bottom.png')
    [WinTest2]::RightDown()
    $log += "`n" + [WinTest2]::Capture($h, 'D:\files\preview_mouse_right.png')
    [WinTest2]::RightUp()
} else {
    $log += "`nno main window"
}
Set-Content 'D:\files\status.txt' $log
Stop-Process -Id $p.Id -Force
