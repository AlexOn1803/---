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

[Sounds]
SchemeName=$(if ($cfg.sounds.enabled) { 'MacGreen' } else { '' })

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
            Register-ScheduledTask -TaskName 'PanelMy' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
            Write-Log '  autostart: scheduled task (elevated)'
        } else {
            # Value name 'PanelMy', as the app's own autostart is likely to use; it also allows only one copy at a time.
            Set-Reg "$CV\Run" 'PanelMy' "`"$($mp.exe)`"" 'String'
            Write-Log '  autostart: Run key'
        }
    }
    if ($mp.startMenuShortcut) {
        $lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\PanelMy.lnk'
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

# ---------------------------------------------------------------- lock screen and sign-in
$LS = $cfg.lockScreen
if ($LS.enabled) {
    $img = switch ($LS.image) { 'dark' { $themes['dark'].Wallpaper } 'light' { $themes['light'].Wallpaper } default { $LS.image } }
    if ($img -and (Test-Path $img)) {
        $lockDir = Join-Path $env:windir 'Web\Screen\MacGreen'
        New-Item -ItemType Directory $lockDir -Force | Out-Null
        $lock = Join-Path $lockDir ('lock' + [IO.Path]::GetExtension($img))
        Copy-Item $img $lock -Force
        $CSP = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\PersonalizationCSP'
        Set-Reg $CSP 'LockScreenImagePath'   $lock 'String'
        Set-Reg $CSP 'LockScreenImageUrl'    $lock 'String'
        Set-Reg $CSP 'LockScreenImageStatus' 1
        Write-Log "Lock screen: $lock"
    }
    if ($LS.noBlurOnSignIn) {
        Set-Reg 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' 'DisableAcrylicBackgroundOnLogon' 1
    }
    if ($LS.noTipsAndFacts) {
        $cdm = "$CV\ContentDeliveryManager"
        Set-Reg $cdm 'RotatingLockScreenEnabled' 0
        Set-Reg $cdm 'RotatingLockScreenOverlayEnabled' 0
        Set-Reg $cdm 'SubscribedContent-338387Enabled' 0
        Set-Reg "$CV\Lock Screen" 'SlideshowEnabled' 0
    }
}

# ---------------------------------------------------------------- taskbar: "End task" on right click
if ($cfg.taskbar.endTaskOnRightClick) {
    Set-Reg "$ADV\TaskbarDeveloperSettings" 'TaskbarEndTask' 1
}

# ---------------------------------------------------------------- Explorer navigation pane
$EX = $cfg.explorer
$navItems = @{
    hideHome     = '{f874310e-b6b7-47dc-bc84-b9e6b38f5903}'
    hideGallery  = '{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}'
    hideNetwork  = '{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}'
    hideLinux    = '{B2B4A4D1-2754-4140-A2EB-9A76D9D7CDC6}'
    hideOneDrive = '{018D5C66-4533-4307-9B53-224DE2ED1FE6}'
}
foreach ($k in $navItems.Keys) {
    if ($EX.$k) {
        Set-Reg "HKCU:\Software\Classes\CLSID\$($navItems[$k])" 'System.IsPinnedToNameSpaceTree' 0
        Write-Log "Navigation pane: $k"
    }
}

# ---------------------------------------------------------------- shortcuts: no arrow, no " - Shortcut"
if ($cfg.desktop.noShortcutArrows) {
    $blank = Join-Path $env:windir 'Resources\Icons\MacGreen\blank.ico'
    New-Item -ItemType Directory (Split-Path $blank) -Force | Out-Null
    Copy-Item (Join-Path $SetupRoot 'icons\blank.ico') $blank -Force
    Set-Reg 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons' '29' "$blank,0" 'String'
    Write-Log 'Shortcut arrows removed'
}
if ($cfg.desktop.noShortcutSuffix) {
    Set-Reg "$CV\Explorer\NamingTemplates" 'ShortcutNameTemplate' '"%s.lnk"' 'String'
}

# ---------------------------------------------------------------- sound scheme (payload\sounds)
$SN = $cfg.sounds
$sndSrc = Join-Path $SetupRoot 'sounds'
if ($SN.enabled -and (Test-Path $sndSrc)) {
    $sndDir = Join-Path $env:windir 'Media\MacGreen'
    New-Item -ItemType Directory $sndDir -Force | Out-Null
    Copy-Item "$sndSrc\*.wav" $sndDir -Force
    $key = 'MacGreen'
    Set-Reg "HKCU:\AppEvents\Schemes\Names\$key" '' $SN.schemeName 'String'
    # event (app\event) -> file
    $map = [ordered]@{
        '.Default\.Default'                = 'default'
        '.Default\Notification.Default'    = 'notification'
        '.Default\SystemNotification'      = 'notification'
        '.Default\SystemAsterisk'          = 'info'
        '.Default\SystemExclamation'       = 'warning'
        '.Default\SystemHand'              = 'error'
        '.Default\CriticalBatteryAlarm'    = 'battery-low'
        '.Default\LowBatteryAlarm'         = 'battery-low'
        '.Default\DeviceConnect'           = 'device-connect'
        '.Default\DeviceDisconnect'        = 'device-disconnect'
        '.Default\DeviceFail'              = 'device-fail'
        '.Default\Notification.Reminder'   = 'reminder'
        '.Default\Notification.IM'         = 'notification'
        '.Default\Notification.Mail'       = 'notification'
        '.Default\WindowsLogon'            = 'logon'
        '.Default\WindowsLogoff'           = 'logoff'
        '.Default\WindowsUnlock'           = 'unlock'
        'Explorer\EmptyRecycleBin'         = 'empty-bin'
    }
    foreach ($ev in $map.Keys) {
        $file = Join-Path $sndDir "$($map[$ev]).wav"
        $evKey = "HKCU:\AppEvents\Schemes\Apps\$ev"
        Set-Reg "$evKey\$key"     '' $file 'String'
        Set-Reg "$evKey\.Current" '' $file 'String'
    }
    Set-Reg 'HKCU:\AppEvents\Schemes' '' $key 'String'
    Write-Log "Sound scheme '$($SN.schemeName)'"
}

# ---------------------------------------------------------------- Windows Terminal colour schemes
$TM = $cfg.terminal
if ($TM.enabled) {
    $schemes = @(
        [ordered]@{ name = 'macOS Green Dark'; background = '#0D1712'; foreground = '#DFE9E2'; cursorColor = '#3DDC84'; selectionBackground = '#1E8449'
            black = '#1C1C1E'; red = '#FF6961'; green = '#30D158'; yellow = '#FFD60A'; blue = '#64AAFF'; purple = '#BF5AF2'; cyan = '#5AD8C4'; white = '#D1D1D6'
            brightBlack = '#6E6E73'; brightRed = '#FF8A80'; brightGreen = '#7FE0A0'; brightYellow = '#FFE57A'; brightBlue = '#8CC4FF'; brightPurple = '#DA8FFF'; brightCyan = '#8EEEDD'; brightWhite = '#FFFFFF' },
        [ordered]@{ name = 'macOS Green Light'; background = '#F6FBF8'; foreground = '#1C1C1E'; cursorColor = '#1E8449'; selectionBackground = '#BFE8CF'
            black = '#1C1C1E'; red = '#D7372F'; green = '#1E8449'; yellow = '#A86A00'; blue = '#0A63C9'; purple = '#8E3FC9'; cyan = '#0E8A7D'; white = '#8E8E93'
            brightBlack = '#6E6E73'; brightRed = '#FF3B30'; brightGreen = '#2FA866'; brightYellow = '#C98A00'; brightBlue = '#007AFF'; brightPurple = '#AF52DE'; brightCyan = '#30B0A0'; brightWhite = '#3A3A3C' }
    )
    $tmTheme = [ordered]@{ name = 'macOS Green'; window = [ordered]@{ applicationTheme = 'system'; useMica = $true }
                           tab = [ordered]@{ background = 'terminalBackground'; unfocusedBackground = '#00000000' }
                           tabRow = [ordered]@{ background = '#00000000'; unfocusedBackground = '#00000000' } }
    $defaults = [ordered]@{
        colorScheme = [ordered]@{ dark = 'macOS Green Dark'; light = 'macOS Green Light' }
        font        = [ordered]@{ face = $TM.font; size = $TM.fontSize }
        opacity     = [int]$TM.opacity
        useAcrylic  = $true
        cursorShape = 'bar'
        padding     = '12'
    }
    $tmDir  = Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState'
    $tmFile = Join-Path $tmDir 'settings.json'
    try {
        New-Item -ItemType Directory $tmDir -Force | Out-Null
        if (Test-Path $tmFile) {
            # Merge into the existing file (comments are stripped by the parser).
            $raw = (Get-Content $tmFile -Raw -Encoding UTF8) -replace '(?m)^\s*//.*$', ''
            $j = $raw | ConvertFrom-Json
            $j | Add-Member -NotePropertyName schemes -NotePropertyValue (@($j.schemes | Where-Object { $_ -and $_.name -notlike 'macOS Green*' }) + $schemes) -Force
            $j | Add-Member -NotePropertyName themes -NotePropertyValue (@($j.themes | Where-Object { $_ -and $_.name -ne 'macOS Green' }) + $tmTheme) -Force
            $j | Add-Member -NotePropertyName theme -NotePropertyValue 'macOS Green' -Force
            if (-not $j.profiles.defaults) { $j.profiles | Add-Member -NotePropertyName defaults -NotePropertyValue ([pscustomobject]@{}) -Force }
            foreach ($k in $defaults.Keys) { $j.profiles.defaults | Add-Member -NotePropertyName $k -NotePropertyValue $defaults[$k] -Force }
        } else {
            $j = [ordered]@{
                '$schema' = 'https://aka.ms/terminal-profiles-schema'
                theme     = 'macOS Green'
                themes    = @($tmTheme)
                profiles  = [ordered]@{ defaults = $defaults; list = @() }
                schemes   = $schemes
            }
        }
        $j | ConvertTo-Json -Depth 12 | Set-Content $tmFile -Encoding UTF8
        Write-Log "Windows Terminal: $tmFile"
    } catch {
        Write-Log "! Windows Terminal settings: $($_.Exception.Message)"
    }
    # Classic console windows (conhost) get the dark scheme's colours too.
    $order = 'black', 'blue', 'green', 'cyan', 'red', 'purple', 'yellow', 'white',
             'brightBlack', 'brightBlue', 'brightGreen', 'brightCyan', 'brightRed', 'brightPurple', 'brightYellow', 'brightWhite'
    for ($i = 0; $i -lt 16; $i++) {
        $hex = $schemes[0][$order[$i]].TrimStart('#')
        $bgr = [Convert]::ToInt32($hex.Substring(4, 2) + $hex.Substring(2, 2) + $hex.Substring(0, 2), 16)
        Set-Reg 'HKCU:\Console' ('ColorTable{0:D2}' -f $i) $bgr
    }
}

# ---------------------------------------------------------------- animations and effects
$FX = $cfg.effects
if ($FX.enabled) {
    $DESK = 'HKCU:\Control Panel\Desktop'
    Set-Reg $DESK 'MenuShowDelay'    ([string]$FX.menuShowDelayMs) 'String'
    Set-Reg 'HKCU:\Control Panel\Mouse' 'MouseHoverTime' ([string]$FX.hoverTimeMs) 'String'
    Set-Reg $ADV  'ExtendedUIHoverTime' ([int]$FX.hoverTimeMs)            # taskbar thumbnails
    Set-Reg $ADV  'TaskbarAnimations' 1
    Set-Reg $DESK 'DragFullWindows' '1' 'String'                       # window contents while dragging
    Set-Reg $DESK 'FontSmoothing'   '2' 'String'                       # ClearType
    Set-Reg $DESK 'FontSmoothingType' 2
    Set-Reg "$CV\Explorer\VisualEffects" 'VisualFXSetting' 0           # let Windows keep its animations on
    Write-Log 'Effects: menus and hover previews faster'
}

# ---------------------------------------------------------------- media player (MPC-HC) as default for video and audio
# Windows 11 does not let a script set a user's default app directly (the choice is hash-protected).
# The supported way is the "default associations" policy: an XML file Windows applies at every sign-in.
$MP = $cfg.mediaPlayer
if ($MP.enabled) {
    $exe = $MP.exe
    if (-not (Test-Path $exe)) {
        $exe = @("$env:ProgramFiles\MPC-HC\mpc-hc64.exe", "${env:ProgramFiles(x86)}\MPC-HC\mpc-hc.exe") |
               Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $exe) {
        Write-Log '! MPC-HC not found: video and audio associations skipped (install it, then run this script again)'
    } else {
        # Register MPC-HC's file types (ProgIDs) for video and audio.
        $reg = Start-Process $exe -ArgumentList '/regvid /regaud' -PassThru -ErrorAction SilentlyContinue
        if ($reg -and -not $reg.WaitForExit(30000)) { $reg | Stop-Process -Force -ErrorAction SilentlyContinue }
        # Its ProgID for each extension: from its registered capabilities, else from HKCR\.ext\OpenWithProgids.
        $caps = $null
        foreach ($root in 'HKLM:\SOFTWARE\RegisteredApplications', 'HKCU:\SOFTWARE\RegisteredApplications') {
            $ra = Get-ItemProperty $root -ErrorAction SilentlyContinue
            if (-not $ra) { continue }
            foreach ($prop in $ra.PSObject.Properties) {
                if ($prop.Name -match 'MPC|Media Player Classic' -and $prop.Value -is [string]) {
                    $caps = (Split-Path $root -Qualifier) + '\' + $prop.Value
                    break
                }
            }
            if ($caps) { break }
        }
        $assoc = if ($caps) { Get-ItemProperty "$caps\FileAssociations" -ErrorAction SilentlyContinue }
        $lines = foreach ($ext in @($MP.video) + @($MP.audio)) {
            $prog = if ($assoc) { $assoc.$ext }
            if (-not $prog) {
                $prog = (Get-Item "Registry::HKEY_CLASSES_ROOT\$ext\OpenWithProgids" -ErrorAction SilentlyContinue).Property |
                        Where-Object { $_ -match 'mpc|mplayerc' } | Select-Object -First 1
            }
            if ($prog) { "  <Association Identifier=`"$ext`" ProgId=`"$prog`" ApplicationName=`"MPC-HC`" />" }
            else { Write-Log "  ! no MPC-HC ProgID for $ext" }
        }
        if ($lines) {
            $xml = Join-Path $env:windir 'System32\MacGreen-DefaultAssociations.xml'
            @('<?xml version="1.0" encoding="UTF-8"?>', '<DefaultAssociations>') + $lines + '</DefaultAssociations>' |
                Set-Content $xml -Encoding UTF8
            Set-Reg 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' 'DefaultAssociationsConfiguration' $xml 'String'
            Write-Log "MPC-HC: $(@($lines).Count) file types, applied from the next sign-in"
        }
    }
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

# ---------------------------------------------------------------- start PanelMy now (otherwise it starts at the next sign-in)
# PanelMy is a .NET 8 desktop app: without the .NET Desktop Runtime (winget list above) it does not start.
$mp = $cfg.mypanel
if ($mp.startAfterSetup -and $mp.exe -and (Test-Path $mp.exe)) {
    # The app targets net8.0, so it needs an 8.x runtime (a 9.x one is not used by default).
    $runtime = Get-ChildItem "$env:ProgramFiles\dotnet\shared\Microsoft.WindowsDesktop.App" -Directory -ErrorAction SilentlyContinue |
               Where-Object { $_.Name -like '8.*' }
    if ($runtime) {
        Start-Sleep -Seconds 3                     # let Explorer finish starting
        # This script runs elevated; started through explorer.exe, PanelMy runs as a normal user process.
        Start-Process explorer.exe -ArgumentList "`"$($mp.exe)`""
        Write-Log 'PanelMy started'
    } else {
        Write-Log '! .NET 8 Desktop Runtime not found: PanelMy will not start until it is installed'
        Write-Log '  (winget install Microsoft.DotNet.DesktopRuntime.8, or https://dotnet.microsoft.com/download/dotnet/8.0)'
    }
}

Write-Log '=== first logon done ==='
