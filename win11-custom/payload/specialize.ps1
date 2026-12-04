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
    $dark = [int](-not $cfg.look.darkMode)
    Set-Reg $PERS 'AppsUseLightTheme'   $dark
    Set-Reg $PERS 'SystemUsesLightTheme' $dark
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
