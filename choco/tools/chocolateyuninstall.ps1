$ErrorActionPreference = 'Stop'

$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'nmerge.lnk'
if (Test-Path $menu) { Remove-Item $menu -Force }
