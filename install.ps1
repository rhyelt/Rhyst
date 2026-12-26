# Installs Rhyst on Windows: one file, on your PATH (no administrator needed).
#   irm https://raw.githubusercontent.com/rhyelt/Rhyst/main/install.ps1 | iex
$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\rhyst'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$url = 'https://github.com/rhyelt/Rhyst/releases/latest/download/rhyst-windows-x86_64.exe'
Write-Host "downloading $url"
Invoke-WebRequest -Uri $url -OutFile (Join-Path $dir 'rhyst.exe')
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($path -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$path;$dir", 'User')
    Write-Host "added $dir to your PATH: open a new terminal"
}
& (Join-Path $dir 'rhyst.exe') setup | Out-Null
Write-Host "installed $dir\rhyst.exe"
