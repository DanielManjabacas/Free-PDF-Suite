# Makes the uninstaller in target\uninstaller, to sign it before making a signed installer. Smart App
# Control looks at each file that runs, so signing only the installer is not enough. The steps are:
# sign the apps, the library of the thumbnails and what this makes, run ISCC /DSigned, and sign the
# installer.
param([string] $Apps = "$PSScriptRoot\..\target\release")
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $false

# Inno Setup leaves the uninstaller there and stops, because it is not signed yet.
$folder = "$PSScriptRoot\..\target\uninstaller"
Remove-Item $folder -Recurse -ErrorAction Ignore
New-Item $folder -ItemType Directory | Out-Null
$output = & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp /DSigned "/DApps=$(Resolve-Path $Apps)" "$PSScriptRoot\setup.iss" 2>&1
$files = @(Get-ChildItem $folder)
if ($files.Count -ne 1) { throw "There is no uninstaller: $output" }
Write-Output "made: $($files[0].FullName)"
exit 0
