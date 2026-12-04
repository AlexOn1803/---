# Runs once as SYSTEM in the "specialize" pass of Windows Setup, before any user exists.
# Machine-wide settings + the Default user profile (every new account copies it).

$ErrorActionPreference = 'Continue'
. "$PSScriptRoot\common.ps1"
$script:LogFile = Join-Path $LogDir 'specialize.log'
$cfg = Get-Config
Write-Log '=== specialize start ==='

# ---------------------------------------------------------------- built-in apps
Write-Log 'Removing provisioned apps'
$provisioned = Get-AppxProvisionedPackage -Online
foreach ($name in $cfg.removeApps) {
    $provisioned | Where-Object DisplayName -EQ $name | ForEach-Object {
        try {
            Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction Stop | Out-Null
            Write-Log "  - $name"
        } catch {
            Write-Log "  ! $name : $($_.Exception.Message)"
        }
    }
}
if (-not $cfg.gaming.keepXbox) {
    $provisioned |
        Where-Object { $_.DisplayName -like 'Microsoft.Xbox*' -or $_.DisplayName -eq 'Microsoft.GamingApp' } |
        ForEach-Object {
            Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction SilentlyContinue | Out-Null
            Write-Log "  - $($_.DisplayName)"
        }
}

# ---------------------------------------------------------------- machine policies
$HKLM = 'HKLM:\SOFTWARE'
$POL  = 'HKLM:\SOFTWARE\Policies\Microsoft'

if ($cfg.privacy.disableTelemetry) {
    Write-Log 'Telemetry off'
    Set-Reg "$POL\Windows\DataCollection" 'AllowTelemetry' 0
    Set-Reg "$POL\Windows\DataCollection" 'DoNotShowFeedbackNotifications' 1
    Set-Reg "$POL\Windows\AppCompat" 'AITEnable' 0
    Set-Reg "$POL\Windows\AppCompat" 'DisableInventory' 1
    Set-Reg "$POL\Windows\Windows Error Reporting" 'Disabled' 1
    Set-Reg "$POL\SQMClient\Windows" 'CEIPEnable' 0
    foreach ($svc in 'DiagTrack', 'dmwappushservice') {
        Set-Reg "HKLM:\SYSTEM\CurrentControlSet\Services\$svc" 'Start' 4
    }
    # Scheduled telemetry tasks
    $tasks = @(
        '\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser',
        '\Microsoft\Windows\Application Experience\ProgramDataUpdater',
        '\Microsoft\Windows\Customer Experience Improvement Program\Consolidator',
        '\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip',
        '\Microsoft\Windows\Feedback\Siuf\DmClient',
        '\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload'
    )
    foreach ($t in $tasks) { schtasks.exe /Change /TN $t /Disable 2>$null | Out-Null }
}
if ($cfg.privacy.disableAdvertisingId) {
    Set-Reg "$POL\Windows\AdvertisingInfo" 'DisabledByGroupPolicy' 1
}
if ($cfg.privacy.disableConsumerFeatures) {
    Write-Log 'Consumer features (auto-installed "suggested" apps) off'
    Set-Reg "$POL\Windows\CloudContent" 'DisableWindowsConsumerFeatures' 1
    Set-Reg "$POL\Windows\CloudContent" 'DisableConsumerAccountStateContent' 1
    Set-Reg "$POL\Windows\CloudContent" 'DisableSoftLanding' 1
}
if ($cfg.ai.disableCopilot) {
    Write-Log 'Copilot off'
    Set-Reg "$POL\Windows\WindowsCopilot" 'TurnOffWindowsCopilot' 1
}
if ($cfg.ai.disableRecall) {
    Write-Log 'Recall off'
    Set-Reg "$POL\Windows\WindowsAI" 'DisableAIDataAnalysis' 1
    Set-Reg "$POL\Windows\WindowsAI" 'AllowRecallEnablement' 0
}
if ($cfg.disableWidgets) {
    Write-Log 'Widgets off'
    Set-Reg "$POL\Dsh" 'AllowNewsAndInterests' 0
}
if ($cfg.removeOneDrive) {
    Set-Reg "$POL\Windows\OneDrive" 'DisableFileSyncNGSC' 1
}

# ---------------------------------------------------------------- performance
if ($cfg.gaming.hardwareGpuScheduling) {
    Write-Log 'Hardware-accelerated GPU scheduling on (applies if the GPU/driver supports it)'
    Set-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' 'HwSchMode' 2
}
# Give foreground games more of the multimedia scheduler (default 20).
Set-Reg "$HKLM\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile" 'SystemResponsiveness' 10
Set-Reg "$HKLM\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games" 'GPU Priority' 8
Set-Reg "$HKLM\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games" 'Priority' 6
Set-Reg "$HKLM\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games" 'Scheduling Category' 'High' 'String'

if ($cfg.gaming.disableVbs) {
    Write-Log 'VBS / Memory Integrity OFF (lower security, some anti-cheats require it ON)'
    Set-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\DeviceGuard' 'EnableVirtualizationBasedSecurity' 0
    Set-Reg 'HKLM:\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity' 'Enabled' 0
}
if ($cfg.gaming.disableGameDvrRecording) {
    Set-Reg "$POL\Windows\GameDVR" 'AllowGameDVR' 0
}

# ---------------------------------------------------------------- Windows capabilities (optional parts)
if ($cfg.removeCapabilities) {
    Write-Log 'Removing capabilities'
    $caps = Get-WindowsCapability -Online | Where-Object State -EQ 'Installed'
    foreach ($prefix in $cfg.removeCapabilities) {
        $caps | Where-Object Name -Like "$prefix*" | ForEach-Object {
            try {
                Remove-WindowsCapability -Online -Name $_.Name -ErrorAction Stop | Out-Null
                Write-Log "  - $($_.Name)"
            } catch { Write-Log "  ! $($_.Name) : $($_.Exception.Message)" }
        }
    }
}

# ---------------------------------------------------------------- optional features
foreach ($f in $cfg.disableFeatures) {
    $feat = Get-WindowsOptionalFeature -Online -FeatureName $f -ErrorAction SilentlyContinue
    if ($feat -and $feat.State -eq 'Enabled') {
        Disable-WindowsOptionalFeature -Online -FeatureName $f -NoRestart -ErrorAction SilentlyContinue | Out-Null
        Write-Log "  feature off: $f"
    }
}
foreach ($f in $cfg.enableFeatures) {
    $feat = Get-WindowsOptionalFeature -Online -FeatureName $f -ErrorAction SilentlyContinue
    if (-not $feat -or $feat.State -eq 'Enabled') { continue }
    try {
        $sxs = Join-Path $SetupRoot 'sxs'
        if ($f -eq 'NetFx3' -and (Test-Path $sxs)) {
            # .NET 3.5 comes from the ISO's sources\sxs (copied by Build-ISO.ps1): no internet needed.
            Enable-WindowsOptionalFeature -Online -FeatureName $f -All -Source $sxs -LimitAccess -NoRestart -ErrorAction Stop | Out-Null
        } else {
            Enable-WindowsOptionalFeature -Online -FeatureName $f -All -NoRestart -ErrorAction Stop | Out-Null
        }
        Write-Log "  feature on: $f"
    } catch { Write-Log "  ! feature $f : $($_.Exception.Message)" }
}

# ---------------------------------------------------------------- services
if ($cfg.services) {
    Write-Log 'Services'
    $startType = @{ Disabled = 4; Manual = 3; Automatic = 2 }
    foreach ($p in $cfg.services.PSObject.Properties) {
        $key = "HKLM:\SYSTEM\CurrentControlSet\Services\$($p.Name)"
        if (-not (Test-Path $key)) { continue }
        if (-not $startType.ContainsKey($p.Value)) { Write-Log "  ! $($p.Name): unknown start type '$($p.Value)'"; continue }
        Set-Reg $key 'Start' $startType[$p.Value]
        Write-Log "  $($p.Name) -> $($p.Value)"
    }
}

# ---------------------------------------------------------------- Microsoft Edge (kept, but quiet)
$EDGE = "$POL\Edge"
if ($cfg.edge.disableStartupBoost)     { Set-Reg $EDGE 'StartupBoostEnabled' 0 }
if ($cfg.edge.disableBackgroundMode)   { Set-Reg $EDGE 'BackgroundModeEnabled' 0 }
if ($cfg.edge.disableSidebarAndCopilot) {
    Set-Reg $EDGE 'HubsSidebarEnabled' 0
    Set-Reg $EDGE 'CopilotCDPPageContext' 0
}
if ($cfg.edge.disableShoppingAndRewards) {
    Set-Reg $EDGE 'EdgeShoppingAssistantEnabled' 0
    Set-Reg $EDGE 'ShowMicrosoftRewards' 0
    Set-Reg $EDGE 'PersonalizationReportingEnabled' 0
}
if ($cfg.edge.hideFirstRunExperience)  { Set-Reg $EDGE 'HideFirstRunExperience' 1 }

# ---------------------------------------------------------------- drivers (payload\drivers)
$drv = Join-Path $SetupRoot 'drivers'
if (Get-ChildItem $drv -Recurse -Filter *.inf -ErrorAction SilentlyContinue) {
    Write-Log 'Installing drivers from C:\Setup\drivers'
    pnputil.exe /add-driver "$drv\*.inf" /subdirs /install 2>&1 | Select-Object -Last 3 | ForEach-Object { Write-Log "  $_" }
}

# ---------------------------------------------------------------- fonts (payload\fonts)
$fontKey = "$HKLM\Microsoft\Windows NT\CurrentVersion\Fonts"
Get-ChildItem (Join-Path $SetupRoot 'fonts') -File -Include *.ttf, *.otf, *.ttc -Recurse -ErrorAction SilentlyContinue |
    ForEach-Object {
        Copy-Item $_.FullName "$env:windir\Fonts\$($_.Name)" -Force
        $kind = if ($_.Extension -eq '.otf') { 'OpenType' } else { 'TrueType' }
        Set-Reg $fontKey "$($_.BaseName) ($kind)" $_.Name 'String'
        Write-Log "  font: $($_.Name)"
    }

# ---------------------------------------------------------------- Default user profile
Write-Log 'Configuring the Default user profile'
$hive = 'HKU\DefUser'
reg.exe load $hive 'C:\Users\Default\NTUSER.DAT' | Out-Null
$U = 'Registry::HKEY_USERS\DefUser'
try {
    $CV  = "$U\Software\Microsoft\Windows\CurrentVersion"
    $ADV = "$CV\Explorer\Advanced"

    if ($cfg.removeOneDrive) {
        # OneDrive installs itself per user from this Run entry on first logon.
        Remove-RegValue "$CV\Run" 'OneDriveSetup'
    }

    if ($cfg.privacy.disableTipsAndSuggestions) {
        $cdm = "$CV\ContentDeliveryManager"
        foreach ($v in 'ContentDeliveryAllowed', 'OemPreInstalledAppsEnabled', 'PreInstalledAppsEnabled',
                       'PreInstalledAppsEverEnabled', 'SilentInstalledAppsEnabled', 'SoftLandingEnabled',
                       'SystemPaneSuggestionsEnabled', 'SubscribedContentEnabled',
                       'SubscribedContent-310093Enabled', 'SubscribedContent-338387Enabled',
                       'SubscribedContent-338388Enabled', 'SubscribedContent-338389Enabled',
                       'SubscribedContent-338393Enabled', 'SubscribedContent-353694Enabled',
                       'SubscribedContent-353696Enabled', 'RotatingLockScreenOverlayEnabled') {
            Set-Reg $cdm $v 0
        }
        Set-Reg "$CV\UserProfileEngagement" 'ScoobeSystemSettingEnabled' 0   # "Let's finish setting up" nag
        Set-Reg $ADV 'Start_IrisRecommendations' 0                            # Start menu "recommended" ads
        Set-Reg $ADV 'ShowSyncProviderNotifications' 0                        # ads in Explorer
        Set-Reg "$CV\Privacy" 'TailoredExperiencesWithDiagnosticDataEnabled' 0
        Set-Reg "$U\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo" 'Enabled' 0
    }
    if ($cfg.privacy.disableBingInStart) {
        Set-Reg "$U\Software\Policies\Microsoft\Windows\Explorer" 'DisableSearchBoxSuggestions' 1
        Set-Reg "$CV\Search" 'BingSearchEnabled' 0
    }
    if ($cfg.ai.disableCopilot) {
        Set-Reg "$U\Software\Policies\Microsoft\Windows\WindowsCopilot" 'TurnOffWindowsCopilot' 1
        Set-Reg $ADV 'ShowCopilotButton' 0
    }
    if ($cfg.ai.disableRecall) {
        Set-Reg "$U\Software\Policies\Microsoft\Windows\WindowsAI" 'DisableAIDataAnalysis' 1
    }

    # ---- look
    $PERS = "$CV\Themes\Personalize"
    $light = [int]($cfg.look.mode -eq 'light')
    Set-Reg $PERS 'AppsUseLightTheme'    $light
    Set-Reg $PERS 'SystemUsesLightTheme' $light
    Set-Reg $PERS 'EnableTransparency'  ([int][bool]$cfg.look.transparency)
    Set-Reg $ADV  'TaskbarAl'           ([int](-not $cfg.look.taskbarAlignLeft))
    if ($cfg.look.hideTaskView) { Set-Reg $ADV 'ShowTaskViewButton' 0 }
    if ($cfg.look.searchAsIcon) { Set-Reg "$CV\Search" 'SearchboxTaskbarMode' 1 }

    # ---- Explorer
    if ($cfg.explorer.openThisPC)          { Set-Reg $ADV 'LaunchTo' 1 }
    Set-Reg $ADV 'HideFileExt' ([int](-not $cfg.explorer.showFileExtensions))
    Set-Reg $ADV 'Hidden'      $(if ($cfg.explorer.showHiddenFiles) { 1 } else { 2 })
    Set-Reg $ADV 'UseCompactMode' ([int][bool]$cfg.explorer.compactView)
    if ($cfg.explorer.hideRecentInQuickAccess) {
        Set-Reg "$CV\Explorer" 'ShowRecent' 0
        Set-Reg "$CV\Explorer" 'ShowFrequent' 0
        Set-Reg $ADV 'Start_TrackDocs' 0
    }

    # ---- gaming / input
    if ($cfg.gaming.gameMode) {
        Set-Reg "$U\Software\Microsoft\GameBar" 'AutoGameModeEnabled' 1
        Set-Reg "$U\Software\Microsoft\GameBar" 'AllowAutoGameMode' 1
    }
    if ($cfg.gaming.disableGameDvrRecording) {
        Set-Reg "$CV\GameDVR" 'AppCaptureEnabled' 0
        Set-Reg "$U\System\GameConfigStore" 'GameDVR_Enabled' 0
    }
    if ($cfg.gaming.disableMouseAcceleration) {
        Set-Reg "$U\Control Panel\Mouse" 'MouseSpeed'      '0' 'String'
        Set-Reg "$U\Control Panel\Mouse" 'MouseThreshold1' '0' 'String'
        Set-Reg "$U\Control Panel\Mouse" 'MouseThreshold2' '0' 'String'
    }
} finally {
    # Every handle into the hive must be gone or the unload fails and the profile stays locked.
    Remove-Variable U, CV, ADV, PERS -ErrorAction SilentlyContinue
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    Start-Sleep -Seconds 1
    reg.exe unload $hive | Out-Null
    if ($LASTEXITCODE -ne 0) { Start-Sleep -Seconds 3; reg.exe unload $hive | Out-Null }
}

Write-Log '=== specialize done ==='
