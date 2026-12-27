# Signs the apps, and makes the installer with them, also signed. Build the apps first.
# Smart App Control looks at each file that runs, so signing only the installer is not enough.
param(
    # The one of the certificate, from: Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert
    [Parameter(Mandatory)] [string] $Thumbprint,
    [string] $Apps = "$PSScriptRoot\..\target\release",
    [string] $InnoSetup = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
)
$ErrorActionPreference = "Stop"

$Apps = Resolve-Path $Apps
$sign = "$PSScriptRoot\sign.ps1"
$names = "free-pdf-reader.exe", "free-pdf-editor.exe", "free_pdf_thumbnails.dll"
& $sign $Thumbprint @($names | ForEach-Object { "$Apps\$_" })

# Inno Setup signs the installer and the uninstaller with this. $q is a quote, and $f the file.
$powershell = (Get-Process -Id $PID).Path
$command = "`$q$powershell`$q -NoProfile -ExecutionPolicy Bypass -File `$q$sign`$q $Thumbprint `$f"
& $InnoSetup /Qp /DSigned "/DApps=$Apps" "/Ssign=$command" "$PSScriptRoot\setup.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)" }
