$ErrorActionPreference = 'Continue'
$status = 'D:\files\status.txt'
$p = Start-Process -FilePath 'D:\files\target\debug\binary-morse.exe' -PassThru -RedirectStandardError 'D:\files\err.txt' -RedirectStandardOutput 'D:\files\out.txt'
Start-Sleep -Seconds 3
$p.Refresh()
if ($p.HasExited) {
    Set-Content $status "EXITED code=$($p.ExitCode)"
} else {
    Set-Content $status "RUNNING pid=$($p.Id) title=$($p.MainWindowTitle)"
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinFg {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
}
"@
    $h = $p.MainWindowHandle
    if ($h -ne [IntPtr]::Zero) {
        [WinFg]::ShowWindow($h, 9) | Out-Null
        [WinFg]::SetForegroundWindow($h) | Out-Null
        Start-Sleep -Seconds 1
        Add-Type -AssemblyName System.Windows.Forms
        Add-Type -AssemblyName System.Drawing
        $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
        $bmp.Save('D:\files\preview.png', [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose()
        $bmp.Dispose()
        Add-Content $status " screenshot=ok"
    } else {
        Add-Content $status " no-window-handle"
    }
    Stop-Process -Id $p.Id -Force
}
