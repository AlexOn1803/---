<#
.SYNOPSIS
    Builds the custom Windows 11 installer from an official Microsoft ISO.

.DESCRIPTION
    Nothing inside install.wim is changed: the official image is installed as is and then
    configured by autounattend.xml + the scripts in payload\ (copied to C:\Setup).

    Two modes:
      -OutputIso   build a new bootable ISO (needs oscdimg.exe from the Windows ADK)
      -UsbDrive    add the files to a USB stick already made with Rufus / Media Creation Tool

.EXAMPLE
    .\Build-ISO.ps1 -SourceIso D:\Win11_25H2_Ukrainian_x64.iso -OutputIso D:\Win11-Custom.iso -UserName Sasha

.EXAMPLE
    .\Build-ISO.ps1 -UsbDrive E: -UserName Sasha
#>
[CmdletBinding(DefaultParameterSetName = 'Iso')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Iso')][string]$SourceIso,
    [Parameter(Mandatory, ParameterSetName = 'Iso')][string]$OutputIso,
    [Parameter(Mandatory, ParameterSetName = 'Usb')][string]$UsbDrive,

    [string]$UserName = 'User',
    [string]$ComputerName = '*',          # * = random name
    [string]$MyPanelPath = "$PSScriptRoot\mypanel",
    [string]$WorkDir = "$env:TEMP\Win11Custom"
)

$ErrorActionPreference = 'Stop'

function Step($text) { Write-Host "`n==> $text" -ForegroundColor Cyan }

if ($UserName -notmatch '^[A-Za-z0-9._-]{1,20}$') {
    throw "UserName '$UserName': use 1-20 Latin letters, digits, '.', '_' or '-'."
}

# ------------------------------------------------------------------ prepare the target folder
if ($PSCmdlet.ParameterSetName -eq 'Iso') {
    $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
               ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    if (-not $isAdmin) { throw 'Run PowerShell as administrator (needed to mount the ISO).' }

    $oscdimg = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\Assessment and Deployment Kit\Deployment Tools\amd64\Oscdimg\oscdimg.exe" -ErrorAction SilentlyContinue |
               Select-Object -First 1 -ExpandProperty FullName
    if (-not $oscdimg) {
        throw "oscdimg.exe not found. Install the Windows ADK 'Deployment Tools' feature:`n" +
              "  winget install Microsoft.WindowsADK`n" +
              "or use -UsbDrive with a USB stick made by Rufus."
    }

    Step "Copying $SourceIso to $WorkDir"
    if (Test-Path $WorkDir) { Remove-Item $WorkDir -Recurse -Force }
    New-Item -ItemType Directory $WorkDir | Out-Null
    $img = Mount-DiskImage -ImagePath (Resolve-Path $SourceIso) -PassThru
    try {
        $src = ($img | Get-Volume).DriveLetter + ':\'
        robocopy $src $WorkDir /E /NFL /NDL /NJH /NJS /R:1 /W:1 | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
    } finally {
        Dismount-DiskImage -ImagePath (Resolve-Path $SourceIso) | Out-Null
    }
    Get-ChildItem $WorkDir -Recurse -File | ForEach-Object { $_.IsReadOnly = $false }
    $target = $WorkDir
} else {
    $target = $UsbDrive.TrimEnd('\') + '\'
    if (-not (Test-Path (Join-Path $target 'sources\boot.wim'))) {
        throw "$target is not a Windows installation USB (sources\boot.wim missing)."
    }
}

if (-not (Test-Path (Join-Path $target 'sources\install.wim')) -and
    -not (Test-Path (Join-Path $target 'sources\install.esd')) -and
    -not (Test-Path (Join-Path $target 'sources\install.swm'))) {
    throw 'No install.wim / install.esd found. Is this a Windows 11 image?'
}

# ------------------------------------------------------------------ autounattend.xml
Step "autounattend.xml (user: $UserName, computer: $ComputerName)"
$xml = Get-Content "$PSScriptRoot\autounattend.xml" -Raw -Encoding UTF8
$xml = $xml.Replace('__USERNAME__', $UserName).Replace('__COMPUTERNAME__', $ComputerName)
[IO.File]::WriteAllText((Join-Path $target 'autounattend.xml'), $xml, (New-Object Text.UTF8Encoding $false))

# ------------------------------------------------------------------ $OEM$ payload
$oem = Join-Path $target 'sources\$OEM$\$1'
Step "Payload -> $oem\Setup  (becomes C:\Setup)"
if (Test-Path "$oem\Setup") { Remove-Item "$oem\Setup" -Recurse -Force }
New-Item -ItemType Directory "$oem\Setup" -Force | Out-Null
Copy-Item "$PSScriptRoot\payload\*" "$oem\Setup" -Recurse -Force
Get-ChildItem "$oem\Setup" -Recurse -Filter '.gitkeep' | Remove-Item -Force

# .NET 3.5 source (sources\sxs of the ISO), copied only when config.json enables NetFx3,
# so it installs without internet.
$wanted = (Get-Content "$oem\Setup\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json).enableFeatures
$sxs = Join-Path $target 'sources\sxs'
if (($wanted -contains 'NetFx3') -and (Test-Path $sxs)) { Copy-Item $sxs "$oem\Setup\sxs" -Recurse -Force }

# Quick sanity check: the config must parse, or every step of the install would fail.
Get-Content "$oem\Setup\config.json" -Raw -Encoding UTF8 | ConvertFrom-Json | Out-Null

$panelFiles = Get-ChildItem $MyPanelPath -Recurse -File -ErrorAction SilentlyContinue |
              Where-Object Name -NE '.gitkeep'
if ($panelFiles) {
    Step "MyPanel -> $oem\MyPanel  (becomes C:\MyPanel)"
    if (Test-Path "$oem\MyPanel") { Remove-Item "$oem\MyPanel" -Recurse -Force }
    New-Item -ItemType Directory "$oem\MyPanel" -Force | Out-Null
    Copy-Item "$MyPanelPath\*" "$oem\MyPanel" -Recurse -Force -Exclude '.gitkeep'
} else {
    Write-Warning "MyPanel not found in $MyPanelPath - the build will not include it."
}

# ------------------------------------------------------------------ ISO
if ($PSCmdlet.ParameterSetName -eq 'Iso') {
    Step "Building $OutputIso"
    $etfs = Join-Path $WorkDir 'boot\etfsboot.com'
    $efi  = Join-Path $WorkDir 'efi\microsoft\boot\efisys.bin'
    $boot = "2#p0,e,b`"$etfs`"#pEF,e,b`"$efi`""
    & $oscdimg -m -o -u2 -udfver102 -lCCCOMA_X64FRE "-bootdata:$boot" $WorkDir $OutputIso
    if ($LASTEXITCODE -ne 0) { throw "oscdimg failed ($LASTEXITCODE)" }
    Remove-Item $WorkDir -Recurse -Force
    Step "Done: $OutputIso"
    Write-Host 'Write it to a USB stick with Rufus (choose "No" when Rufus offers its own Windows customisation).'
} else {
    Step "Done: $target is ready"
}
