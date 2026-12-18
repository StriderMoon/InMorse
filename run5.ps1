Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public class WinTest {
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
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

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
                return string.Format("captured {0}x{1} printwindow={2}", w, hh, ok);
            }
        }
    }

    public static void MoveToCenter(IntPtr h) {
        RECT r;
        GetWindowRect(h, out r);
        SetCursorPos(r.Left + (r.Right - r.Left) / 2 - 120, r.Top + (r.Bottom - r.Top) / 2);
        Thread.Sleep(200);
    }

    public static void Wheel(int notches) {
        mouse_event(0x0800, 0, 0, -120 * notches, UIntPtr.Zero);
        Thread.Sleep(400);
    }

    public static void KeyDown(byte vk) { keybd_event(vk, 0, 0, UIntPtr.Zero); Thread.Sleep(200); }
    public static void KeyUp(byte vk) { keybd_event(vk, 0, 2, UIntPtr.Zero); Thread.Sleep(200); }
    public static void LeftDown() { mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(200); }
    public static void LeftUp() { mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(200); }
}
"@
$p = Start-Process -FilePath 'D:\files\target\debug\binary-morse.exe' -PassThru
Start-Sleep -Seconds 3
$h = [WinTest]::FindMain([uint32]$p.Id)
$log = "main=$h"
if ($h -ne [IntPtr]::Zero) {
    [WinTest]::Focus($h)
    [WinTest]::MoveToCenter($h)
    [WinTest]::Wheel(8)
    $log += "`n" + [WinTest]::Capture($h, 'D:\files\preview_scroll.png')
    [WinTest]::LeftDown()
    $log += "`n" + [WinTest]::Capture($h, 'D:\files\preview_mouse.png')
    [WinTest]::LeftUp()
    [WinTest]::Wheel(-20)
    [WinTest]::KeyDown(0x41)
    $log += "`n" + [WinTest]::Capture($h, 'D:\files\preview_key.png')
    [WinTest]::KeyUp(0x41)
} else {
    $log += "`nno main window"
}
Set-Content 'D:\files\status.txt' $log
Stop-Process -Id $p.Id -Force
