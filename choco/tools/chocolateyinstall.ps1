$ErrorActionPreference = 'Stop'

$tools = Split-Path -Parent $MyInvocation.MyCommand.Definition

# A folder left by an earlier version would get its own command.
Get-ChildItem $tools -Directory -Filter 'nmerge-*' | Remove-Item -Recurse -Force

Install-ChocolateyZipPackage `
    -PackageName $env:ChocolateyPackageName `
    -UnzipLocation $tools `
    -Url64bit 'https://github.com/gokouten/nmerge/releases/download/v0.15/nmerge-0.15-Windows.zip' `
    -Checksum64 '8a840475b433de78c87ede87d6958ad3543ac43e3681760b3810ab1b373c4e70' `
    -ChecksumType64 'sha256'

$exe = Join-Path $tools 'nmerge-0.15\nmerge.exe'
# A window program: the command returns at once instead of waiting for it to close.
New-Item "$exe.gui" -ItemType File -Force | Out-Null

$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'nmerge.lnk'
Install-ChocolateyShortcut -ShortcutFilePath $menu -TargetPath $exe
