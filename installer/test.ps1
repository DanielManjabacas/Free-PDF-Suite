# Installs the apps without questions, checks what is there, and removes them again.
$ErrorActionPreference = "Stop"

function Assert($condition, $what) {
    if (-not $condition) { throw "Failed: $what" }
    Write-Output "ok: $what"
}

$setup = Resolve-Path "$PSScriptRoot\..\target\installer\free-pdf-suite-setup.exe"
$folder = "$env:LOCALAPPDATA\Programs\Free PDF Suite"
$classes = "HKCU:\Software\Classes"
$options = "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER"

$install = Start-Process $setup $options -Wait -PassThru
Assert ($install.ExitCode -eq 0) "the installer ends well"
foreach ($app in "Reader", "Editor") {
    $exe = "$folder\free-pdf-$($app.ToLower()).exe"
    Assert (Test-Path $exe) "$app is installed"
    $menu = [Environment]::GetFolderPath("Programs")
    Assert (Test-Path "$menu\Free PDF $app.lnk") "$app is in the start menu"
    $command = (Get-ItemProperty "$classes\FreePDFSuite.$app.pdf\shell\open\command")."(default)"
    Assert ($command -eq "`"$exe`" `"%1`"") "$app opens PDFs"
    $capabilities = (Get-ItemProperty "HKCU:\Software\RegisteredApplications")."FreePDF$app"
    $kind = (Get-ItemProperty "HKCU:\$capabilities\FileAssociations").".pdf"
    Assert ($kind -eq "FreePDFSuite.$app.pdf") "$app can be the default app"
}
$kind = (Get-ItemProperty "$classes\.fpdfproj")."(default)"
Assert ($kind -eq "FreePDFSuite.Project") "projects open with the editor"

# The uninstaller goes on from a copy of itself, so its end is not the end.
Start-Process "$folder\unins000.exe" $options[0..2] -Wait
for ($try = 0; (Test-Path $folder) -and $try -lt 30; $try++) { Start-Sleep 1 }
Assert (-not (Test-Path $folder)) "the uninstaller removes the apps"
Assert (-not (Test-Path "$classes\FreePDFSuite.Reader.pdf")) "the uninstaller removes the keys"
