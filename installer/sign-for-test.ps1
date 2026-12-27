# Signs files with a certificate that only this computer trusts, to test the installer. Only for the
# computers of GitHub Actions: it needs an administrator.
param([Parameter(Mandatory)] [string[]] $Files)
$ErrorActionPreference = "Stop"

$name = "CN=Free PDF Suite test"
$certificate = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $name | Select-Object -First 1
if (-not $certificate) {
    $certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject $name -CertStoreLocation Cert:\CurrentUser\My
    $public = New-TemporaryFile
    Export-Certificate -Cert $certificate -FilePath $public | Out-Null
    Import-Certificate $public -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
}
foreach ($file in $Files) {
    # The uninstaller has another extension until it is installed.
    $program = "$env:TEMP\$(New-Guid).exe"
    Copy-Item $file $program
    $signature = Set-AuthenticodeSignature $program $certificate -HashAlgorithm SHA256
    if ($signature.Status -ne "Valid") { throw "Can't sign ${file}: $($signature.StatusMessage)" }
    Move-Item $program $file -Force
    Write-Output "signed: $file"
}
