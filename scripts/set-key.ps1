# Asks for an API key and stores it in .env.local under the given variable name.
# The key is read as a SecureString, so the console shows asterisks and no log ever sees it.
#
#   set-key.ps1                                   # ELEVENLABS_API_KEY
#   set-key.ps1 -Name ANTHROPIC_API_KEY           # Claude API key
param(
    [ValidateSet('ELEVENLABS_API_KEY', 'ANTHROPIC_API_KEY')]
    [string]$Name = 'ELEVENLABS_API_KEY'
)
$ErrorActionPreference = 'Stop'

$presets = @{
    ELEVENLABS_API_KEY = @{ Title = 'Ключ ElevenLabs'; Url = 'https://elevenlabs.io/app/settings/api-keys'; Prefix = 'sk_' }
    ANTHROPIC_API_KEY  = @{ Title = 'Ключ Claude API'; Url = 'https://platform.claude.com/settings/keys'; Prefix = 'sk-ant-' }
}
$preset = $presets[$Name]
$envFile = Join-Path (Split-Path $PSScriptRoot -Parent) '.env.local'

Write-Host ''
Write-Host $preset.Title -ForegroundColor Cyan
Write-Host "Створи його тут: $($preset.Url)"
Write-Host 'Встав ключ правою кнопкою миші або Ctrl+V і натисни Enter. Замість ключа ти побачиш зірочки.'
Write-Host ''

$secure = Read-Host -AsSecureString 'Ключ'
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
    $key = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr).Trim()
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
}

if ([string]::IsNullOrWhiteSpace($key)) {
    Write-Host 'Ключ не введено, нічого не змінено.' -ForegroundColor Yellow
    exit 1
}
if ($key -match '\s') {
    Write-Host 'У ключі є пробіли. Схоже, скопійовано щось інше. Нічого не збережено.' -ForegroundColor Yellow
    exit 1
}
if (-not $key.StartsWith($preset.Prefix)) {
    Write-Host "$($preset.Title) починається з $($preset.Prefix), а цей ні. Схоже, скопійовано інший ключ. Нічого не збережено." -ForegroundColor Yellow
    exit 1
}

# Keep any other lines already in the file, replace only this variable.
$lines = @()
if (Test-Path $envFile) {
    $lines = @(Get-Content $envFile | Where-Object { $_ -notmatch "^\s*$Name\s*=" })
}
$lines += "$Name=$key"

# UTF-8 without BOM: a BOM would corrupt the first variable name for dotenv parsers.
[IO.File]::WriteAllText($envFile, (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))

Write-Host 'Ключ збережено.' -ForegroundColor Green
