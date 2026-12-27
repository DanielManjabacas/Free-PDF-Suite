# Installs the apps without questions, checks what is there, and removes them again.
$ErrorActionPreference = "Stop"

# The apps are for ordinary users. In a process of an administrator, as those of GitHub Actions are,
# Windows ignores the libraries of the user, such as the one of the thumbnails. The rest of the test
# then goes on as a new user.
$me = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if ($me.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $name = "pdf-$(Get-Random)"
    $password = ConvertTo-SecureString "$(New-Guid)-A" -AsPlainText -Force
    New-LocalUser $name -Password $password | Out-Null
    Add-LocalGroupMember -Group "Users" -Member $name
    $output = New-TemporaryFile
    $errors = New-TemporaryFile
    $test = Start-Process pwsh "-NoProfile", "-File", "`"$PSCommandPath`"" -Wait -PassThru `
        -Credential ([PSCredential]::new($name, $password)) -LoadUserProfile `
        -WorkingDirectory $PSScriptRoot `
        -RedirectStandardOutput $output -RedirectStandardError $errors
    Get-Content $output, $errors
    Remove-LocalUser $name
    exit $test.ExitCode
}
# The new user gets the variables of the administrator, and Windows finds the other folders by them.
$profiles = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList"
$env:USERPROFILE = Get-ItemPropertyValue "$profiles\$($me.Identity.User)" ProfileImagePath
$env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
$env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
$env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
New-Item $env:TEMP -ItemType Directory -Force | Out-Null

function Assert($condition, $what) {
    if (-not $condition) { throw "Failed: $what" }
    Write-Output "ok: $what"
}

$setup = Resolve-Path "$PSScriptRoot\..\target\installer\free-pdf-suite-setup.exe"
$folder = "$env:LOCALAPPDATA\Programs\Free PDF Suite"
$classes = "HKCU:\Software\Classes"
$log = "$env:TEMP\free-pdf-setup.log"
$options = "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/LOG=$log"

# If the installer is signed, so must be all that it runs and installs.
$signed = (Get-AuthenticodeSignature $setup).Status -ne "NotSigned"
function AssertSigned($file) {
    $signature = Get-AuthenticodeSignature $file
    Assert ($signature.Status -eq "Valid") "$(Split-Path $file -Leaf) is signed ($($signature.Status))"
}
if ($signed) { AssertSigned $setup }

$install = Start-Process $setup $options -PassThru
$null = $install.Handle # Without it there is no exit code.
# The installer goes on from a program that it extracts, which is only there while it runs. It can't
# be read until it is complete.
$extracted = "it was not there"
while (-not $install.WaitForExit(50)) {
    if (-not $signed -or $extracted -eq "Valid") { continue }
    try {
        Get-ChildItem "$env:TEMP\is-*.tmp\*.tmp" | Select-Object -First 1 | ForEach-Object {
            $extracted = "$((Get-AuthenticodeSignature $_.FullName).Status)"
        }
    } catch { $extracted = "$_" }
}
if ($install.ExitCode -ne 0 -and (Test-Path $log)) { Get-Content $log -Tail 30 }
Assert ($install.ExitCode -eq 0) "the installer ends well ($($install.ExitCode))"
if ($signed) {
    Assert ($extracted -eq "Valid") "the program that the installer extracts is signed ($extracted)"
}
$programs = @(Get-ChildItem $folder -Recurse -Include "*.exe", "*.dll")
Assert ($programs.Count -eq 4) "there are two apps, a library and an uninstaller"
$version = (Get-Item $setup).VersionInfo.ProductVersion.Trim()
foreach ($program in $programs) {
    if ($signed) { AssertSigned $program.FullName }
    $about = $program.VersionInfo
    $names = "$($about.ProductName)".Trim(), "$($about.ProductVersion)".Trim()
    Assert (-not (Compare-Object $names @("Free PDF Suite", $version))) "$($program.Name) says what it is ($names)"
}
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

# Asks Windows for the picture of a PDF, as the Explorer does. Only the user can choose the default
# app, so the test has a kind of file of its own that opens with the reader.
Add-Type @"
using System;
using System.Runtime.InteropServices;

[ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"),
 InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IShellItemImageFactory {
    [PreserveSig] int GetImage(long size, int flags, out IntPtr image);
}

public static class Shell {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(
        string path, IntPtr context, [MarshalAs(UnmanagedType.LPStruct)] Guid kind,
        [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);

    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr image);

    // Zero if there is a thumbnail, and not only an icon.
    public static int Thumbnail(string path) {
        IShellItemImageFactory item;
        SHCreateItemFromParsingName(path, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out item);
        const int ThumbnailOnly = 8;
        IntPtr image;
        int result = item.GetImage(256L << 32 | 256L, ThumbnailOnly, out image);
        if (image != IntPtr.Zero) DeleteObject(image);
        return result;
    }
}
"@
$samples = Resolve-Path "$PSScriptRoot\..\crates\engine\tests\samples"
New-Item "$classes\.fpdftest" -Value "FreePDFSuite.Reader.pdf" | Out-Null
foreach ($name in "three-pages", "password-secreto") {
    Copy-Item "$samples\$name.pdf" "$env:TEMP\$name.fpdftest"
}
$result = [Shell]::Thumbnail("$env:TEMP\three-pages.fpdftest")
Assert ($result -eq 0) "PDFs show their first page (0x$($result.ToString('x')))"
$result = [Shell]::Thumbnail("$env:TEMP\password-secreto.fpdftest")
Assert ($result -ne 0) "PDFs with a password show the icon (0x$($result.ToString('x')))"
Remove-Item "$classes\.fpdftest", "$env:TEMP\*.fpdftest"

# An update that finds an app open gives up by itself, and leaves what there was.
$inUse = [IO.File]::Open("$folder\free-pdf-reader.exe", "Open", "Read", "Read")
$update = Start-Process $setup ($options + "/NOCLOSEAPPLICATIONS") -Wait -PassThru
$inUse.Close()
Assert ($update.ExitCode -ne 0) "an update stops if an app is open"
foreach ($app in "reader", "editor") {
    Assert (Test-Path "$folder\free-pdf-$app.exe") "the $app is still there"
}
$update = Start-Process $setup ($options + "/NOCLOSEAPPLICATIONS") -Wait -PassThru
Assert ($update.ExitCode -eq 0) "the next try updates the apps"

# The uninstaller goes on from a copy of itself, so its end is not the end.
Start-Process "$folder\unins000.exe" $options[0..2] -Wait
for ($try = 0; (Test-Path $folder) -and $try -lt 30; $try++) { Start-Sleep 1 }
Assert (-not (Test-Path $folder)) "the uninstaller removes the apps"
Assert (-not (Test-Path "$classes\FreePDFSuite.Reader.pdf")) "the uninstaller removes the keys"
