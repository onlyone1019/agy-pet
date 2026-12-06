$ErrorActionPreference = "Stop"
$PluginDir = Join-Path $env:USERPROFILE ".gemini\config\plugins\agy-pet"
$Ctl = Join-Path $PluginDir "bin\pet-ctl.mjs"

if (Test-Path $Ctl) {
  try { node $Ctl stop | Out-Null } catch {}
}
Get-Process -Name "desktop-pet-*" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
for ($i = 0; $i -lt 15; $i++) {
  if (-not (Get-Process -Name "desktop-pet-*" -ErrorAction SilentlyContinue)) { break }
  Start-Sleep -Milliseconds 200
}

if (Test-Path $PluginDir) {
  Remove-Item -Recurse -Force $PluginDir
}
Write-Host "Uninstalled Agy Pet from $PluginDir (pets in ~/.antigravity/pets/ were preserved)."
