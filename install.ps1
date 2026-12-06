# Agy Pet installer for Windows (PowerShell)
# Usage:
#   Local clone:  .\install.ps1
#   Remote:       $env:AGY_PET_REPO="<owner>/agy-pet"; irm https://raw.githubusercontent.com/<owner>/agy-pet/main/install.ps1 | iex

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$PluginRoot = Join-Path $env:USERPROFILE ".gemini\config\plugins"
$PluginDir  = Join-Path $PluginRoot "agy-pet"
$PetsDir    = Join-Path $env:USERPROFILE ".antigravity\pets"
New-Item -ItemType Directory -Force -Path $PluginRoot, $PetsDir | Out-Null

function Stop-AgyPetProcesses {
  $Ctl = Join-Path $PluginDir "bin\pet-ctl.mjs"
  if (Test-Path $Ctl) {
    try { node $Ctl stop | Out-Null } catch {}
  }
  Get-Process -Name "desktop-pet-*" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  for ($i = 0; $i -lt 15; $i++) {
    if (-not (Get-Process -Name "desktop-pet-*" -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 200
  }
}

Stop-AgyPetProcesses

$ScriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { "" }

if ($ScriptDir -and (Test-Path (Join-Path $ScriptDir "plugin.json"))) {
  Write-Host "Installing Agy Pet from local source: $ScriptDir"
  if (Test-Path $PluginDir) { Remove-Item -Recurse -Force $PluginDir }
  New-Item -ItemType Directory -Force -Path (Join-Path $PluginDir "bin"), (Join-Path $PluginDir "sidecars"), (Join-Path $PluginDir "skills") | Out-Null

  Copy-Item (Join-Path $ScriptDir "plugin.json"), (Join-Path $ScriptDir "hooks.json"), (Join-Path $ScriptDir "README.md"), (Join-Path $ScriptDir "LICENSE") $PluginDir
  if (Test-Path (Join-Path $ScriptDir "assets")) { Copy-Item -Recurse (Join-Path $ScriptDir "assets") $PluginDir }
  if (Test-Path (Join-Path $ScriptDir "default-pets")) { Copy-Item -Recurse (Join-Path $ScriptDir "default-pets") $PluginDir }
  Copy-Item (Join-Path $ScriptDir "bin\pet-hook.mjs"), (Join-Path $ScriptDir "bin\pet-ctl.mjs"), (Join-Path $ScriptDir "bin\validate-pet.mjs") (Join-Path $PluginDir "bin")
  Copy-Item -Recurse (Join-Path $ScriptDir "sidecars\pet-panel") (Join-Path $PluginDir "sidecars")
  Copy-Item -Recurse (Join-Path $ScriptDir "skills\agy-pet") (Join-Path $PluginDir "skills")
  if (Test-Path (Join-Path $ScriptDir "skills\hatch-pet")) { Copy-Item -Recurse (Join-Path $ScriptDir "skills\hatch-pet") (Join-Path $PluginDir "skills") }

  $Prebuilt = Join-Path $ScriptDir "bin\desktop-pet-win32-x64.exe"
  $Built    = Join-Path $ScriptDir "tauri-pet\target\release\desktop-pet.exe"
  $DestBin  = Join-Path $PluginDir "bin\desktop-pet-win32-x64.exe"

  if (Test-Path $Prebuilt) {
    Copy-Item $Prebuilt $DestBin
  } elseif (Test-Path $Built) {
    Copy-Item $Built $DestBin
  } elseif (Get-Command cargo -ErrorAction SilentlyContinue) {
    Write-Host "Building Tauri binary with cargo (first build may take ~1-2 min)..."
    Push-Location (Join-Path $ScriptDir "tauri-pet")
    try { cargo build --release } finally { Pop-Location }
    Copy-Item $Built $DestBin
  } else {
    Write-Warning "No prebuilt desktop-pet-win32-x64.exe found and cargo is not installed."
  }
} else {
  $Repo = $env:AGY_PET_REPO
  if (-not $Repo) {
    throw "Set `$env:AGY_PET_REPO='<owner>/agy-pet' for remote installation."
  }
  $Asset = "agy-pet-win32-x64.zip"
  $Url   = "https://github.com/$Repo/releases/latest/download/$Asset"
  $TmpZip = Join-Path $env:TEMP ("agy-pet-" + [Guid]::NewGuid().ToString("N") + ".zip")
  try {
    Write-Host "Downloading $Url..."
    Invoke-WebRequest -Uri $Url -OutFile $TmpZip
    if (Test-Path $PluginDir) { Remove-Item -Recurse -Force $PluginDir }
    Expand-Archive -Path $TmpZip -DestinationPath $PluginRoot -Force
  } finally {
    Remove-Item -Force $TmpZip -ErrorAction SilentlyContinue
  }
}

$DefaultPetSrc = Join-Path $PluginDir "default-pets\agy-spark"
if ((Test-Path $DefaultPetSrc) -and ((Get-ChildItem $PetsDir -Force | Measure-Object).Count -eq 0)) {
  Copy-Item -Recurse $DefaultPetSrc (Join-Path $PetsDir "agy-spark")
}

Write-Host ""
Write-Host "Agy Pet installed to: $PluginDir"
Write-Host "Standalone pets directory: $PetsDir"
Write-Host "Open Antigravity -> right auxiliary pane '+' -> Agy Pet to configure and launch!"
