Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Desktop {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    public delegate bool Visit(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] public static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point point);
    public static uint OwnerAt(int x, int y) {
        uint owner; GetWindowThreadProcessId(WindowFromPoint(new Point { X = x, Y = y }), out owner);
        return owner;
    }
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out Rect value, int size);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr dialog, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr a, string text);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
    public static IntPtr Find(uint process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            var title = new StringBuilder(200); GetWindowText(window, title, 200);
            Rect r; DwmGetWindowAttribute(window, 9, out r, 16);
            if (owner == process && IsWindowVisible(window) && title.Length > 0 && r.Right - r.Left > 300) { found = window; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
[void][Desktop]::SetProcessDPIAware()

function Wait-Window($Process, $Seconds = 40) {
    $until = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $until) {
        if ($Process.HasExited) { throw "$($Process.ProcessName) stopped with code $($Process.ExitCode)" }
        $window = [Desktop]::Find($Process.Id)
        if ($window -ne [IntPtr]::Zero) { return $window }
        Start-Sleep -Milliseconds 250
    }
    throw "$($Process.ProcessName) showed no window"
}

function Save-Screen($Path) {
    $picture = [Drawing.Bitmap]::new([Desktop]::GetSystemMetrics(0), [Desktop]::GetSystemMetrics(1))
    $canvas = [Drawing.Graphics]::FromImage($picture)
    $canvas.CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save($Path)
    $canvas.Dispose(); $picture.Dispose()
}

function Save-Window($Window, $Path) {
    [void][Desktop]::SetWindowPos($Window, [IntPtr]::new(-1), 10, 10, 0, 0, 0x0041)
    [void][Desktop]::SetWindowPos($Window, [IntPtr]::new(-2), 10, 10, 0, 0, 0x0041)
    [void][Desktop]::SetForegroundWindow($Window)
    Start-Sleep -Milliseconds 700
    $r = [Desktop+Rect]::new()
    [void][Desktop]::DwmGetWindowAttribute($Window, 9, [ref]$r, 16)
    $picture = [Drawing.Bitmap]::new($r.Right - $r.Left, $r.Bottom - $r.Top)
    $canvas = [Drawing.Graphics]::FromImage($picture)
    $canvas.CopyFromScreen($r.Left, $r.Top, 0, 0, $picture.Size)
    $picture.Save($Path)
    $canvas.Dispose(); $picture.Dispose()
}

function Find-Part($Window, $Id, $Seconds = 5) {
    $root = [Windows.Automation.AutomationElement]::FromHandle($Window)
    $by = [Windows.Automation.AutomationElement]::AutomationIdProperty
    $value = $Id
    if ($Id.StartsWith('=')) {
        $by = [Windows.Automation.AutomationElement]::NameProperty
        $value = $Id.Substring(1)
    }
    $wanted = [Windows.Automation.PropertyCondition]::new($by, $value)
    $until = (Get-Date).AddSeconds($Seconds)
    do {
        $part = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $wanted)
        if ($part) { return $part }
        Start-Sleep -Milliseconds 200
    } while ((Get-Date) -lt $until)
    throw "the window has no part named $Id"
}

function Press-Part($Window, $Id) {
    $part = Find-Part $Window $Id
    $part.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 600
}

function Get-Downloads {
    (New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
}

function Choose-File($Path) {
    $fileName = 1148
    $confirm = 1
    $setText = 0x000C
    $click = 0x00F5
    $dialog = [Desktop]::FindWindow('#32770', 'Send files to your phone')
    if ($dialog -eq [IntPtr]::Zero) { throw 'the file dialog is not open' }
    $name = [Desktop]::GetDlgItem($dialog, $fileName)
    $button = [Desktop]::GetDlgItem($dialog, $confirm)
    if ($name -eq [IntPtr]::Zero -or $button -eq [IntPtr]::Zero) { throw 'the file dialog has no name box or no button' }
    [void][Desktop]::SendMessage($name, $setText, [IntPtr]::Zero, "`"$Path`"")
    Start-Sleep -Milliseconds 400
    [void][Desktop]::PostMessage($button, $click, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Write-Part($Window, $Id, $Text) {
    $part = Find-Part $Window $Id
    $part.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text)
    Start-Sleep -Milliseconds 400
}

function Click-Part($Window, $Id) {
    $box = Get-Box $Window $Id
    [void][Desktop]::SetForegroundWindow($Window)
    [void][Desktop]::SetCursorPos([int]($box.Left + $box.Width / 2), [int]($box.Top + $box.Height / 2))
    Start-Sleep -Milliseconds 200
    [Desktop]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Desktop]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}

function Send-Keys($Keys) {
    [Windows.Forms.SendKeys]::SendWait($Keys)
    Start-Sleep -Milliseconds 400
}

function Assert-Typed($Expected) {
    $until = (Get-Date).AddSeconds(5)
    do {
        $typed = Send-Cue 'typed'
        if ($typed -ceq $Expected) { return }
    } while ((Get-Date) -lt $until)
    throw "the phone was sent '$typed', not '$Expected'"
}

function Switch-On($Window, $Id) {
    $switch = (Find-Part $Window $Id).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if ($switch.Current.ToggleState -ne 'On') { $switch.Toggle() }
    Start-Sleep -Milliseconds 600
}

function Set-PrivateClipboard($Text) {
    $data = [Windows.Forms.DataObject]::new()
    $data.SetText($Text)
    $data.SetData('ExcludeClipboardContentFromMonitorProcessing', [IO.MemoryStream]::new([byte[]](1, 0, 0, 0)))
    [Windows.Forms.Clipboard]::SetDataObject($data, $true)
}

function Assert-Copied($Expected) {
    $until = (Get-Date).AddSeconds(5)
    do {
        $copied = Send-Cue 'copied'
        if ($copied -ceq $Expected) { return }
    } while ((Get-Date) -lt $until)
    throw "the phone's clipboard holds '$copied', not '$Expected'"
}

function Get-Box($Window, $Id) { (Find-Part $Window $Id).Current.BoundingRectangle }

function Show-Part($Window, $Id) {
    $part = Find-Part $Window $Id
    $part.GetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    Start-Sleep -Milliseconds 400
}

function Send-Cue($Name) {
    $answer = Invoke-RestMethod "http://127.0.0.1:47800/stage/$Name" -TimeoutSec 10
    Start-Sleep -Seconds 1
    $answer
}

function Get-Family($Id) {
    $all = Get-CimInstance Win32_Process
    $family = @($Id)
    do {
        $before = $family.Count
        $family += @($all | Where-Object { $_.ParentProcessId -in $family -and $_.ProcessId -notin $family } | ForEach-Object ProcessId)
    } while ($family.Count -gt $before)
    $family
}

function Measure-App($Name, $State, $Process) {
    $family = Get-Family $Process.Id
    $counters = Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $_.IDProcess -in $family }
    $sum = { param($field) [math]::Round(($counters | Measure-Object $field -Sum).Sum / 1MB, 1) }
    [pscustomobject]@{
        App = $Name
        State = $State
        Processes = $family.Count
        TaskManagerMB = & $sum WorkingSetPrivate
        CommittedMB = & $sum PrivateBytes
        WorkingSetMB = & $sum WorkingSet
    }
}

function Set-Dark($Dark) {
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    New-Item $key -Force | Out-Null
    foreach ($name in 'AppsUseLightTheme', 'SystemUsesLightTheme') {
        Set-ItemProperty $key $name ([int](-not $Dark)) -Type DWord
    }
}

function Start-Stage($Program, $Out, $Extra) {
    $start = @{
        FilePath = $Program
        PassThru = $true
        NoNewWindow = $true
        RedirectStandardOutput = "$Out/stage.txt"
        RedirectStandardError = "$Out/stage-errors.txt"
    }
    if ($Extra) { $start.ArgumentList = $Extra }
    $stage = Start-Process @start
    $until = (Get-Date).AddSeconds(30)
    while ((Get-Content "$Out/stage.txt" -ErrorAction SilentlyContinue) -notcontains 'ready') {
        if ($stage.HasExited -or (Get-Date) -gt $until) {
            throw "The stage did not start. $(Get-Content "$Out/stage-errors.txt")"
        }
        Start-Sleep -Milliseconds 200
    }
    $stage
}

function Start-Native($Program, $Out, $Name, $Account = 'stage') {
    $env:RUST_BACKTRACE = '1'
    Start-Process $Program '--profile', $Account -PassThru -NoNewWindow `
        -RedirectStandardError "$Out/$Name-errors.txt" -RedirectStandardOutput "$Out/$Name-output.txt"
}

function Save-Crashes($Path) {
    Start-Sleep -Seconds 2
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Level = 1, 2 } -MaxEvents 5 -ErrorAction SilentlyContinue |
        Format-List TimeCreated, ProviderName, Message | Out-String -Width 200 | Set-Content $Path
}
