# Shared helpers for specialize.ps1 and firstlogon.ps1.

$SetupRoot = 'C:\Setup'
$LogDir    = Join-Path $SetupRoot 'logs'
New-Item -ItemType Directory -Path $LogDir -Force | Out-Null

function Write-Log {
    param([string]$Message)
    $line = '{0:yyyy-MM-dd HH:mm:ss}  {1}' -f (Get-Date), $Message
    Add-Content -Path $script:LogFile -Value $line -Encoding UTF8
    Write-Host $line
}

function Get-Config {
    $path = Join-Path $SetupRoot 'config.json'
    Get-Content -Path $path -Raw -Encoding UTF8 | ConvertFrom-Json
}

# Create the key if needed and set one value. Errors are logged, never fatal:
# one failed tweak must not stop the rest of the setup.
function Set-Reg {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][AllowEmptyString()][string]$Name,
        [Parameter(Mandatory)][AllowEmptyString()]$Value,
        [ValidateSet('DWord', 'String', 'ExpandString', 'Binary', 'QWord')][string]$Type = 'DWord'
    )
    try {
        if (-not (Test-Path -LiteralPath $Path)) {
            New-Item -Path $Path -Force | Out-Null
        }
        if ($Name -eq '') {
            Set-Item -LiteralPath $Path -Value $Value
        } else {
            New-ItemProperty -LiteralPath $Path -Name $Name -Value $Value -PropertyType $Type -Force | Out-Null
        }
    } catch {
        Write-Log "  ! $Path\$Name : $($_.Exception.Message)"
    }
}

function Remove-RegValue {
    param([string]$Path, [string]$Name)
    if (Test-Path -LiteralPath $Path) {
        Remove-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction SilentlyContinue
    }
}

# "#RRGGBB" -> DWORD in the ABGR order DWM and Explorer use.
function ConvertTo-AbgrDword {
    param([string]$Hex)
    $h = $Hex.TrimStart('#')
    $r = [Convert]::ToInt32($h.Substring(0, 2), 16)
    $g = [Convert]::ToInt32($h.Substring(2, 2), 16)
    $b = [Convert]::ToInt32($h.Substring(4, 2), 16)
    # 4278190080 = 0xFF000000 as Int64 (the hex literal would be a negative Int32 in PS 5.1).
    [int64]$u = [int64]4278190080 -bor ([int64]$b -shl 16) -bor ([int64]$g -shl 8) -bor [int64]$r
    [BitConverter]::ToInt32([BitConverter]::GetBytes($u), 0)
}
