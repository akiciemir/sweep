#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'sweep'),
    [string]$Token = $env:GH_TOKEN,
    [switch]$FromSource
)

$ErrorActionPreference = 'Stop'
$repo = 'akiciemir/sweep'
$exe = Join-Path $InstallDir 'sweep.exe'

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Get-Process sweep -ErrorAction SilentlyContinue | Stop-Process -Force
# Windows keeps the exe locked until the process has left the list.
for ($i = 0; $i -lt 100 -and (Get-Process sweep -ErrorAction SilentlyContinue); $i++) {
    Start-Sleep -Milliseconds 50
}

if ($FromSource) {
    $root = $PSScriptRoot
    if (-not (Test-Path (Join-Path $root 'Cargo.toml'))) {
        throw 'Cargo.toml not found next to install.ps1.'
    }
    Push-Location $root
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
    } finally {
        Pop-Location
    }
    Copy-Item (Join-Path $root 'target\release\sweep.exe') $exe -Force
} else {
    $headers = @{}
    if ($Token) {
        $headers.Authorization = "Bearer $Token"
    }
    $url = "https://github.com/$repo/releases/latest/download/sweep.exe"
    Invoke-WebRequest -Uri $url -OutFile $exe -UseBasicParsing -Headers $headers
}

$programs = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $programs 'Sweep.lnk'))
$link.TargetPath = $exe
$link.WorkingDirectory = $InstallDir
$link.Description = 'See what fills your disk and clean up safely'
$link.Save()

Write-Host "Sweep installed at $exe"
Write-Host 'Open Sweep from the Start Menu.'
