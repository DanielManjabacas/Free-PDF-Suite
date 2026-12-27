# Signs files with a certificate of the user, which can also be on a card or in the cloud.
param(
    [Parameter(Mandatory)] [string] $Thumbprint,
    [Parameter(Mandatory, ValueFromRemainingArguments)] [string[]] $Files
)
$ErrorActionPreference = "Stop"

$certificate = Get-Item "Cert:\CurrentUser\My\$Thumbprint"
foreach ($file in $Files) {
    # The time makes the signature last longer than the certificate. Its server can be busy.
    for ($try = 1; ; $try++) {
        $signature = Set-AuthenticodeSignature $file $certificate -HashAlgorithm SHA256 `
            -IncludeChain NotRoot -TimestampServer "http://time.certum.pl"
        if ($signature.Status -eq "Valid" -and $signature.TimeStamperCertificate) { break }
        if ($try -eq 3) { throw "Can't sign ${file}: $($signature.StatusMessage)" }
        Start-Sleep 5
    }
    Write-Output "signed: $file"
}
