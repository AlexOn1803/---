# Runs once at the first logon of the account created by autounattend.xml (as that user, elevated).
# Installs apps, MyPanel, the context menu and the visual settings that need a real user session.

$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\common.ps1"
$script:LogFile = Join-Path $LogDir 'firstlogon.log'
$cfg = Get-Config
Write-Log "=== first logon start ($env:USERNAME) ==="

$CV  = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'
$ADV = "$CV\Explorer\Advanced"

# ---------------------------------------------------------------- power plan
if ($cfg.gaming.highPerformancePowerPlan) {
    Write-Log 'Power plan: High performance'
    powercfg.exe /setactive SCHEME_MIN | Out-Null
}

# ---------------------------------------------------------------- theme: accent, dark + light .theme files, wallpaper
$L = $cfg.look
if ($L.accentColor) {
    Write-Log "Accent color $($L.accentColor)"
    $abgr = ConvertTo-AbgrDword $L.accentColor
    Set-Reg "$CV\Explorer\Accent" 'AccentColorMenu' $abgr
    Set-Reg "$CV\Explorer\Accent" 'StartColorMenu'  $abgr
    Set-Reg 'HKCU:\Software\Microsoft\Windows\DWM' 'AccentColor'       $abgr
    Set-Reg 'HKCU:\Software\Microsoft\Windows\DWM' 'ColorizationColor' $abgr
    Set-Reg 'HKCU:\Software\Microsoft\Windows\DWM' 'ColorPrevalence'   ([int][bool]$L.accentOnTitleBars)
    Set-Reg "$CV\Themes\Personalize" 'ColorPrevalence' 0                     # not on taskbar/Start
}
# Switching themes must not reset our cursors and desktop icons.
Set-Reg "$CV\Themes" 'ThemeChangesMousePointers' 0
Set-Reg "$CV\Themes" 'ThemeChangesDesktopIcons'  0

# Selection / link colour of classic windows (Control Panel, Properties, regedit, Notepad...).
# Stored as "R G B" in HKCU\Control Panel\Colors and written into both .theme files,
# so switching between the dark and light theme keeps it.
$selColors = ''
if ($L.classicSelectionColor) {
    $h = $L.classicSelectionColor.TrimStart('#')
    $rgb = '{0} {1} {2}' -f [Convert]::ToInt32($h.Substring(0, 2), 16), [Convert]::ToInt32($h.Substring(2, 2), 16), [Convert]::ToInt32($h.Substring(4, 2), 16)
    $selColors = "[Control Panel\Colors]`r`nHilight=$rgb`r`nHilightText=255 255 255`r`nHotTrackingColor=$rgb`r`nMenuHilight=$rgb`r`n"
    foreach ($n in 'Hilight', 'HotTrackingColor', 'MenuHilight') { Set-Reg 'HKCU:\Control Panel\Colors' $n $rgb 'String' }
    Set-Reg 'HKCU:\Control Panel\Colors' 'HilightText' '255 255 255' 'String'
    # Apply now as well (the registry alone takes effect at the next sign-in).
    Add-Type -Namespace Win32 -Name SysColor -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetSysColors(int n, int[] elements, int[] colors);'
    $bgr = [Convert]::ToInt32($h.Substring(4, 2) + $h.Substring(2, 2) + $h.Substring(0, 2), 16)   # COLORREF = 0x00BBGGRR
    # COLOR_HIGHLIGHT 13, COLOR_HIGHLIGHTTEXT 14, COLOR_HOTLIGHT 26, COLOR_MENUHILIGHT 29
    [Win32.SysColor]::SetSysColors(4, [int[]](13, 14, 26, 29), [int[]]($bgr, 0xFFFFFF, $bgr, $bgr)) | Out-Null
    Write-Log "Classic selection colour $($L.classicSelectionColor) ($rgb)"
}

$wpDir = Join-Path $env:windir 'Web\Wallpaper\MacGreen'
New-Item -ItemType Directory $wpDir -Force | Out-Null
$themeDir = Join-Path $env:windir 'Resources\Themes'
$themes = @{}
foreach ($v in @(
        @{ Mode = 'dark';  Title = 'темна';  Src = $L.wallpaperDark;  Default = 'Web\Wallpaper\Windows\img19.jpg' },
        @{ Mode = 'light'; Title = 'світла'; Src = $L.wallpaperLight; Default = 'Web\Wallpaper\Windows\img0.jpg' })) {
    $wp = Join-Path $env:windir $v.Default
    if ($v.Src -and (Test-Path $v.Src)) {
        $wp = Join-Path $wpDir ("$($v.Mode)" + [IO.Path]::GetExtension($v.Src))
        Copy-Item $v.Src $wp -Force
    }
    $sys = if ($v.Mode -eq 'dark') { 'Dark' } else { 'Light' }
    $argb = '0XC4' + $L.accentColor.TrimStart('#').ToUpper()
    $file = Join-Path $themeDir ("MacGreen-$($v.Mode).theme")
    @"
[Theme]
DisplayName=$($L.themeName) ($($v.Title))

[Control Panel\Desktop]
Wallpaper=$wp
TileWallpaper=0
WallpaperStyle=10

[VisualStyles]
Path=%SystemRoot%\resources\Themes\Aero\Aero.msstyles
ColorStyle=NormalColor
Size=NormalSize
AutoColorization=0
ColorizationColor=$argb
SystemMode=$sys
AppMode=$sys
VisualStyleVersion=10

[MasterThemeSelector]
MTSM=RJSPBS

$selColors
"@ | Set-Content -Path $file -Encoding Unicode
    $themes[$v.Mode] = @{ File = $file; Wallpaper = $wp }
    Write-Log "Theme file: $file"
}

$active = $themes[$(if ($L.mode -eq 'light') { 'light' } else { 'dark' })]
Set-Reg "$CV\Themes" 'CurrentTheme' $active.File 'String'
Write-Log "Wallpaper $($active.Wallpaper)"
Add-Type -Namespace Win32 -Name Wall -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int SystemParametersInfo(int uAction, int uParam, string lpvParam, int fuWinIni);
'@
# SPI_SETDESKWALLPAPER = 0x14, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE = 3
[Win32.Wall]::SystemParametersInfo(0x14, 0, $active.Wallpaper, 3) | Out-Null

# ---------------------------------------------------------------- own cursor set (payload\cursors)
$curSrc = Join-Path $SetupRoot 'cursors'
if ($cfg.cursors.enabled -and (Test-Path $curSrc)) {
    $inf = Get-ChildItem $curSrc -Filter *.inf -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($inf) {
        # Most cursor packs ship an install.inf: let Windows install it as the pack intends.
        Write-Log "Cursors: installing $($inf.Name)"
        Start-Process rundll32.exe -ArgumentList "setupapi.dll,InstallHinfSection DefaultInstall 132 `"$($inf.FullName)`"" -Wait
    } else {
        $roles = 'Arrow', 'Help', 'AppStarting', 'Wait', 'Crosshair', 'IBeam', 'NWPen', 'No', 'SizeNS',
                 'SizeWE', 'SizeNWSE', 'SizeNESW', 'SizeAll', 'UpArrow', 'Hand', 'Pin', 'Person'
        $dest = Join-Path $env:windir 'Cursors\MyCursors'
        New-Item -ItemType Directory $dest -Force | Out-Null
        $CUR = 'HKCU:\Control Panel\Cursors'
        $scheme = @()
        foreach ($role in $roles) {
            $f = Get-ChildItem $curSrc -File -Recurse -ErrorAction SilentlyContinue |
                 Where-Object { $_.BaseName -eq $role -and $_.Extension -in '.cur', '.ani' } | Select-Object -First 1
            if ($f) {
                Copy-Item $f.FullName (Join-Path $dest $f.Name) -Force
                $path = "%SystemRoot%\Cursors\MyCursors\$($f.Name)"
                Set-Reg $CUR $role $path 'ExpandString'
                $scheme += $path
            } else {
                $scheme += ''
            }
        }
        if ($scheme -join '') {
            Set-Reg $CUR '' $cfg.cursors.schemeName 'String'
            Set-Reg $CUR 'Scheme Source' 1
            # Saved as a named scheme too, so it shows in Mouse settings > Pointers.
            Set-Reg 'HKCU:\Control Panel\Cursors\Schemes' $cfg.cursors.schemeName ($scheme -join ',') 'ExpandString'
            Add-Type -Namespace Win32 -Name Cur -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfo(int a, int b, System.IntPtr c, int d);'
            [Win32.Cur]::SystemParametersInfo(0x57, 0, [IntPtr]::Zero, 3) | Out-Null   # SPI_SETCURSORS: reload now
            Write-Log "Cursors: scheme '$($cfg.cursors.schemeName)' applied"
        } else {
            Write-Log 'Cursors: no .cur/.ani files with known names found, skipped'
        }
    }
}

# ---------------------------------------------------------------- classic context menu
# HKCU\Software\Classes lives in UsrClass.dat, which only exists once the user is created,
# so these keys are written here and not in specialize.ps1.
$CLS = 'HKCU:\Software\Classes'
if ($cfg.look.classicContextMenu) {
    Write-Log 'Classic context menu'
    Set-Reg "$CLS\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32" '' '' 'String'
}

# ---------------------------------------------------------------- own context-menu items
$targets = @{
    file       = '*\shell'
    folder     = 'Directory\shell'
    background = 'Directory\Background\shell'
    drive      = 'Drive\shell'
    desktop    = 'DesktopBackground\Shell'
}
foreach ($item in $cfg.contextMenu) {
    $base = $targets[$item.target]
    if (-not $base) { Write-Log "  ! unknown target '$($item.target)' for $($item.id)"; continue }
    $key = "$CLS\$base\$($item.id)"
    Set-Reg $key 'MUIVerb' $item.title 'String'
    if ($item.icon)     { Set-Reg $key 'Icon' $item.icon 'String' }
    if ($item.extended) { Set-Reg $key 'Extended' '' 'String' }      # only with Shift + right click
    Set-Reg "$key\command" '' $item.command 'String'
    Write-Log "  + context menu: $($item.title) [$($item.target)]"
}

# ---------------------------------------------------------------- MyPanel
$mp = $cfg.mypanel
if ($mp.exe -and (Test-Path $mp.exe)) {
    Write-Log "MyPanel found: $($mp.exe)"
    if ($mp.autostart) {
        if ($mp.runAsAdmin) {
            # A Run key cannot start an elevated app without a UAC prompt; a logon task can.
            $action    = New-ScheduledTaskAction -Execute $mp.exe
            $trigger   = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
            $principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -RunLevel Highest -LogonType Interactive
            $settings  = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
            Register-ScheduledTask -TaskName 'MyPanel' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
            Write-Log '  autostart: scheduled task (elevated)'
        } else {
            Set-Reg "$CV\Run" 'MyPanel' "`"$($mp.exe)`"" 'String'
            Write-Log '  autostart: Run key'
        }
    }
    if ($mp.startMenuShortcut) {
        $lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\MyPanel.lnk'
        $sh  = New-Object -ComObject WScript.Shell
        $s   = $sh.CreateShortcut($lnk)
        $s.TargetPath       = $mp.exe
        $s.WorkingDirectory = Split-Path $mp.exe
        $s.Save()
    }
} else {
    Write-Log "MyPanel not found at '$($mp.exe)', skipped"
}

# ---------------------------------------------------------------- local installers (payload\apps)
foreach ($inst in $cfg.localInstallers) {
    if (-not $inst.enabled) { continue }
    $file = Join-Path $SetupRoot "apps\$($inst.file)"
    if (-not (Test-Path $file)) { Write-Log "  ! installer not found: $file"; continue }
    Write-Log "Installing $($inst.file)"
    if ($file -like '*.msi') {
        $p = Start-Process msiexec.exe -ArgumentList "/i `"$file`" $($inst.args)" -Wait -PassThru
    } else {
        $p = Start-Process $file -ArgumentList $inst.args -Wait -PassThru
    }
    Write-Log "  exit code $($p.ExitCode)"
}

# ---------------------------------------------------------------- winget apps
function Get-Winget {
    # winget (App Installer) is registered per user and may need a moment after first logon.
    Add-AppxPackage -RegisterByFamilyName -MainPackage 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe' -ErrorAction SilentlyContinue
    $exe = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'
    if (Test-Path $exe) { return $exe }
    return $null
}

if ($cfg.winget.Count -gt 0) {
    $winget = $null
    for ($i = 0; $i -lt 30 -and -not $winget; $i++) {           # up to ~5 minutes
        try {
            Invoke-WebRequest 'http://www.msftconnecttest.com/connecttest.txt' -UseBasicParsing -TimeoutSec 5 | Out-Null
            $winget = Get-Winget
        } catch { }
        if (-not $winget) { Start-Sleep -Seconds 10 }
    }
    if (-not $winget) {
        Write-Log '! winget or internet not available: apps from "winget" were not installed'
        Write-Log '  Run C:\Setup\firstlogon.ps1 again later (as administrator) to retry.'
    } else {
        foreach ($id in $cfg.winget) {
            Write-Log "winget install $id"
            & $winget install --id $id --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1 |
                Select-Object -Last 2 | ForEach-Object { Write-Log "  $_" }
        }
    }
}

# ---------------------------------------------------------------- Nilesoft Shell config
$nsDir = Join-Path $env:ProgramFiles 'Nilesoft Shell'
$nsCfg = Join-Path $SetupRoot 'nilesoft\shell.nss'
if ((Test-Path "$nsDir\shell.exe") -and (Test-Path $nsCfg)) {
    Write-Log 'Nilesoft Shell: applying shell.nss'
    $orig = Join-Path $nsDir 'shell.nss'
    if ((Test-Path $orig) -and -not (Test-Path "$orig.orig")) { Copy-Item $orig "$orig.orig" }
    Copy-Item $nsCfg $orig -Force
    # Start-Process without -Wait: if Shell shows a message box it must not block the script.
    Start-Process "$nsDir\shell.exe" -ArgumentList '-register', '-treat', '-silent'
    Start-Sleep -Seconds 5
}

# ---------------------------------------------------------------- icons (also runnable on its own later)
if ($cfg.icons.enabled) {
    & (Join-Path $SetupRoot 'apply-icons.ps1') -NoRestart
}

# ---------------------------------------------------------------- restart Explorer
Write-Log 'Restarting Explorer'
Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }

Write-Log '=== first logon done ==='
