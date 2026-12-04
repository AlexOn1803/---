# Applies the icon set (C:\Setup\icons) through the registry only: no system files are changed,
# so Windows updates do not undo it. Called by firstlogon.ps1; safe to run again as administrator,
# e.g. after installing programs that set their own file-type icons:
#   powershell -ExecutionPolicy Bypass -File C:\Setup\apply-icons.ps1
param([switch]$NoRestart)

$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\common.ps1"
$script:LogFile = Join-Path $LogDir 'icons.log'
$cfg = Get-Config
$I = $cfg.icons
Write-Log '=== icons ==='

$src = Join-Path $SetupRoot 'icons'
$dst = Join-Path $env:windir 'Resources\Icons\MacGreen'
if (-not (Test-Path $src)) { Write-Log "! $src not found"; return }
New-Item -ItemType Directory $dst -Force | Out-Null
Copy-Item "$src\*.ico" $dst -Force
function Ico([string]$name) { Join-Path $dst "$name.ico" }

$EXP = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer'

# ---------------------------------------------------------------- folders
if ($I.folders) {
    Write-Log 'Folders'
    Set-Reg "$EXP\Shell Icons" '3' (Ico 'folder') 'String'        # closed folder
    Set-Reg "$EXP\Shell Icons" '4' (Ico 'folder-open') 'String'   # open folder
}

# ---------------------------------------------------------------- user folders (Desktop, Documents, ...)
if ($I.specialFolders) {
    Write-Log 'User folders'
    $shell = New-Object -ComObject Shell.Application
    $special = @(
        @{ Name = 'desktop';   Path = [Environment]::GetFolderPath('Desktop');     Clsid = '{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}' },
        @{ Name = 'documents'; Path = [Environment]::GetFolderPath('MyDocuments'); Clsid = '{d3162b92-9365-467a-956b-92703aca08af}' },
        @{ Name = 'downloads'; Path = $shell.NameSpace('shell:Downloads').Self.Path; Clsid = '{088e3905-0323-4b02-9826-5d99428e115f}' },
        @{ Name = 'pictures';  Path = [Environment]::GetFolderPath('MyPictures');  Clsid = '{24ad3ad4-a569-4530-98e1-ab02f9417aa8}' },
        @{ Name = 'music';     Path = [Environment]::GetFolderPath('MyMusic');     Clsid = '{3dfdf296-dbec-4fb4-81d1-6a3438bcf4de}' },
        @{ Name = 'videos';    Path = [Environment]::GetFolderPath('MyVideos');    Clsid = '{f86fa3ab-70d2-4fc7-9c99-fcbf05467f3a}' }
    )
    foreach ($f in $special) {
        $ico = Ico "folder-$($f.Name)"
        # Icon in "This PC" and the navigation pane
        Set-Reg "HKCU:\Software\Classes\CLSID\$($f.Clsid)\DefaultIcon" '' $ico 'String'
        # Icon of the folder itself (desktop.ini keeps its localized name line)
        if ($f.Path -and (Test-Path $f.Path)) {
            $ini = Join-Path $f.Path 'desktop.ini'
            $lines = @()
            if (Test-Path $ini) {
                $lines = Get-Content $ini -Encoding Unicode -ErrorAction SilentlyContinue |
                         Where-Object { $_ -notmatch '^\s*IconResource\s*=' }
                attrib.exe -s -h "$ini" | Out-Null
            }
            if (-not ($lines -match '^\s*\[\.ShellClassInfo\]')) { $lines = @('[.ShellClassInfo]') + $lines }
            $out = foreach ($l in $lines) { $l; if ($l -match '^\s*\[\.ShellClassInfo\]') { "IconResource=$ico,0" } }
            Set-Content $ini $out -Encoding Unicode
            attrib.exe +s +h "$ini" | Out-Null
            attrib.exe +r "$($f.Path)" | Out-Null      # a folder reads desktop.ini only when it is read-only/system
        }
    }
}

# ---------------------------------------------------------------- drives (fixed disks present now)
if ($I.drives) {
    Write-Log 'Drives'
    $sysDrive = $env:SystemDrive.TrimEnd(':')
    Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object {
        $letter = $_.DeviceID.TrimEnd(':')
        $name = if ($letter -eq $sysDrive) { 'drive-system' } else { 'drive' }
        Set-Reg "$EXP\DriveIcons\$letter\DefaultIcon" '' (Ico $name) 'String'
        Write-Log "  $letter`: $name"
    }
}

# ---------------------------------------------------------------- desktop icons (same place as "Desktop icon settings")
if ($I.desktopIcons) {
    Write-Log 'This PC, user folder, network, recycle bin'
    $DI = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID'
    Set-Reg "$DI\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon" '' (Ico 'this-pc') 'String'
    Set-Reg "$DI\{59031a47-3f72-44a7-89c5-5595fe6b30ee}\DefaultIcon" '' (Ico 'folder-user') 'String'
    Set-Reg "$DI\{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}\DefaultIcon" '' (Ico 'network') 'String'
    $bin = "$DI\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon"
    Set-Reg $bin ''      "$(Ico 'recycle-empty'),0" 'String'
    Set-Reg $bin 'empty' "$(Ico 'recycle-empty'),0" 'String'
    Set-Reg $bin 'full'  "$(Ico 'recycle-full'),0"  'String'
}

# ---------------------------------------------------------------- file types
if ($I.fileTypes) {
    Write-Log 'File types'
    $types = [ordered]@{
        'file-pdf'     = '.pdf'
        'file-archive' = '.zip', '.7z', '.rar', '.tar', '.gz'
        'file-image'   = '.jpg', '.jpeg', '.png', '.webp', '.gif', '.bmp', '.heic'
        'file-video'   = '.mp4', '.mkv', '.avi', '.mov', '.webm', '.wmv'
        'file-audio'   = '.mp3', '.flac', '.wav', '.ogg', '.m4a', '.aac'
        'file-text'    = '.txt', '.log', '.ini', '.md', '.cfg'
        'file-doc'     = '.docx', '.doc', '.odt', '.rtf'
        'file-sheet'   = '.xlsx', '.xls', '.csv', '.ods'
    }
    foreach ($icon in $types.Keys) {
        foreach ($ext in $types[$icon]) {
            # The icon comes from the file type's ProgID: the one the user chose, else the default one.
            $progIds = @(
                (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$ext\UserChoice" -ErrorAction SilentlyContinue).ProgId,
                (Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\$ext" -ErrorAction SilentlyContinue).'(default)'
            ) | Where-Object { $_ } | Select-Object -Unique
            if (-not $progIds) {
                # No program for this type yet: give it its own ProgID that only carries the icon.
                $progIds = @("MacGreen$ext")
                Set-Reg "HKCU:\Software\Classes\$ext" '' "MacGreen$ext" 'String'
            }
            foreach ($p in $progIds) {
                Set-Reg "HKCU:\Software\Classes\$p\DefaultIcon" '' (Ico $icon) 'String'
            }
        }
    }
}

# ---------------------------------------------------------------- refresh
ie4uinit.exe -show 2>$null
if (-not $NoRestart) {
    Stop-Process -Name explorer -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
}
Write-Log '=== icons done ==='
