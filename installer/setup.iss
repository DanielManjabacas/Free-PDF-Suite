; Makes the installer of both apps with Inno Setup: https://jrsoftware.org/isinfo.php
; Build the apps first, and then run: ISCC installer\setup.iss
; The apps come from target\release, or from the folder in /DApps=...

#ifndef Apps
  #define Apps "..\target\release"
#endif
#define Reader "free-pdf-reader.exe"
#define Editor "free-pdf-editor.exe"
; Shows the first page of PDFs in the Explorer, which can have it open at any time. Each build has
; another name, so that updates never have to replace a file in use.
#define Thumbnails "free_pdf_thumbnails.dll"
#define InstalledThumbnails "thumbnails-" + Copy(GetSHA1OfFile(AddBackslash(Apps) + Thumbnails), 1, 8) + ".dll"
#define Version GetStringFileInfo(AddBackslash(Apps) + Reader, "ProductVersion")
#define Site "https://github.com/DanielManjabacas/Free-PDF-Suite"

[Setup]
; Never change it: new versions replace the old ones because of it, and the apps look for it to know
; that they can update themselves. See crates\updates.
AppId={{6E0A3C52-93B7-4C0E-9D0B-5B7D0C2F4A18}
AppName=Free PDF Suite
AppVersion={#Version}
AppVerName=Free PDF Suite {#Version}
AppPublisher=Free PDF Suite
AppPublisherURL={#Site}
AppSupportURL={#Site}/issues
AppUpdatesURL={#Site}/releases
; For the current user, so it needs no administrator. With /ALLUSERS it is for everyone.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline
DefaultDirName={autopf}\Free PDF Suite
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
SetupIconFile=..\assets\suite.ico
UninstallDisplayIcon={app}\suite.ico
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename=free-pdf-suite-setup
VersionInfoVersion={#Version}
VersionInfoProductTextVersion={#Version}
; Takes the uninstaller already signed from that folder. See uninstaller.ps1.
#ifdef Signed
SignedUninstaller=yes
SignedUninstallerDir=..\target\uninstaller
#endif

; The official languages of the European Union that Inno Setup has. The first one is for the rest.
[Languages]
Name: en; MessagesFile: "compiler:Default.isl"
Name: bg; MessagesFile: "compiler:Languages\Bulgarian.isl"
Name: cs; MessagesFile: "compiler:Languages\Czech.isl"
Name: da; MessagesFile: "compiler:Languages\Danish.isl"
Name: de; MessagesFile: "compiler:Languages\German.isl"
Name: es; MessagesFile: "compiler:Languages\Spanish.isl"
Name: fi; MessagesFile: "compiler:Languages\Finnish.isl"
Name: fr; MessagesFile: "compiler:Languages\French.isl"
Name: hu; MessagesFile: "compiler:Languages\Hungarian.isl"
Name: it; MessagesFile: "compiler:Languages\Italian.isl"
Name: nl; MessagesFile: "compiler:Languages\Dutch.isl"
Name: pl; MessagesFile: "compiler:Languages\Polish.isl"
Name: pt; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: sk; MessagesFile: "compiler:Languages\Slovak.isl"
Name: sl; MessagesFile: "compiler:Languages\Slovenian.isl"
Name: sv; MessagesFile: "compiler:Languages\Swedish.isl"

; The same texts as in crates\language\languages.
[CustomMessages]
en.MakeDefault=Use as the default PDF reader
bg.MakeDefault=Използване като четец на PDF по подразбиране
cs.MakeDefault=Používat jako výchozí čtečku PDF
da.MakeDefault=Brug som standardlæser til PDF
de.MakeDefault=Als Standard-PDF-Reader verwenden
es.MakeDefault=Usar como lector de PDF predeterminado
fi.MakeDefault=Käytä oletusarvoisena PDF-lukijana
fr.MakeDefault=Utiliser comme lecteur PDF par défaut
hu.MakeDefault=Használat alapértelmezett PDF-olvasóként
it.MakeDefault=Usa come lettore PDF predefinito
nl.MakeDefault=Als standaard-pdf-lezer gebruiken
pl.MakeDefault=Używaj jako domyślnego czytnika PDF
pt.MakeDefault=Usar como leitor de PDF predefinido
sk.MakeDefault=Používať ako predvolenú čítačku PDF
sl.MakeDefault=Uporabi kot privzeti bralnik PDF
sv.MakeDefault=Använd som standardläsare för PDF

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Apps}\{#Reader}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Apps}\{#Editor}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Apps}\{#Thumbnails}"; DestDir: "{app}"; DestName: "{#InstalledThumbnails}"; Flags: ignoreversion onlyifdoesntexist
Source: "..\assets\suite.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Free PDF Reader"; Filename: "{app}\{#Reader}"
Name: "{autoprograms}\Free PDF Editor"; Filename: "{app}\{#Editor}"
Name: "{autodesktop}\Free PDF Reader"; Filename: "{app}\{#Reader}"; Tasks: desktopicon
Name: "{autodesktop}\Free PDF Editor"; Filename: "{app}\{#Editor}"; Tasks: desktopicon

[Registry]
; "Open with" for PDFs. The reader writes the same keys: see apps\reader\src\default_app.rs.
#define Classes "Software\Classes"
#define ReaderPdf "FreePDFSuite.Reader.pdf"
#define EditorPdf "FreePDFSuite.Editor.pdf"
#define Project "FreePDFSuite.Project"
Root: HKA; Subkey: "{#Classes}\{#ReaderPdf}"; ValueType: string; ValueData: "PDF"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Classes}\{#ReaderPdf}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Reader},0"
Root: HKA; Subkey: "{#Classes}\{#ReaderPdf}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Reader}"" ""%1"""
Root: HKA; Subkey: "{#Classes}\{#EditorPdf}"; ValueType: string; ValueData: "PDF"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Classes}\{#EditorPdf}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Editor},0"
Root: HKA; Subkey: "{#Classes}\{#EditorPdf}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Editor}"" ""%1"""
Root: HKA; Subkey: "{#Classes}\.pdf\OpenWithProgids"; ValueType: string; ValueName: "{#ReaderPdf}"; Flags: uninsdeletevalue
Root: HKA; Subkey: "{#Classes}\.pdf\OpenWithProgids"; ValueType: string; ValueName: "{#EditorPdf}"; Flags: uninsdeletevalue

; The first page of PDFs as their picture, while they open with one of the apps: see
; crates\thumbnails. The first code is the one of that library, and the second one is what Windows
; calls thumbnails.
#define ThumbnailsClass "{{8F0D5A64-2C1B-4E8E-A3F7-51C9D27BE604}"
#define ThumbnailsKey "ShellEx\{{E357FCCD-A995-4576-B01F-234630154E96}"
Root: HKA; Subkey: "{#Classes}\CLSID\{#ThumbnailsClass}"; ValueType: string; ValueData: "Free PDF Suite thumbnails"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Classes}\CLSID\{#ThumbnailsClass}\InprocServer32"; ValueType: string; ValueData: "{app}\{#InstalledThumbnails}"
Root: HKA; Subkey: "{#Classes}\CLSID\{#ThumbnailsClass}\InprocServer32"; ValueType: string; ValueName: "ThreadingModel"; ValueData: "Apartment"
Root: HKA; Subkey: "{#Classes}\{#ReaderPdf}\{#ThumbnailsKey}"; ValueType: string; ValueData: "{#ThumbnailsClass}"
Root: HKA; Subkey: "{#Classes}\{#EditorPdf}\{#ThumbnailsKey}"; ValueType: string; ValueData: "{#ThumbnailsClass}"

; Projects open with the editor.
Root: HKA; Subkey: "{#Classes}\{#Project}"; ValueType: string; ValueData: "Free PDF Editor"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Classes}\{#Project}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Editor},0"
Root: HKA; Subkey: "{#Classes}\{#Project}\shell\open\command"; ValueType: string; ValueData: """{app}\{#Editor}"" ""%1"""
Root: HKA; Subkey: "{#Classes}\.fpdfproj"; ValueType: string; ValueData: "{#Project}"; Flags: uninsdeletekey

; Puts both apps in the default apps of the settings of Windows.
#define Capabilities "Software\Free PDF Suite"
Root: HKA; Subkey: "{#Capabilities}"; Flags: uninsdeletekey
Root: HKA; Subkey: "{#Capabilities}\Reader\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Free PDF Reader"
Root: HKA; Subkey: "{#Capabilities}\Reader\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Free PDF Reader"
Root: HKA; Subkey: "{#Capabilities}\Reader\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#ReaderPdf}"
Root: HKA; Subkey: "{#Capabilities}\Editor\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Free PDF Editor"
Root: HKA; Subkey: "{#Capabilities}\Editor\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Free PDF Editor"
Root: HKA; Subkey: "{#Capabilities}\Editor\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#EditorPdf}"
Root: HKA; Subkey: "{#Capabilities}\Editor\Capabilities\FileAssociations"; ValueType: string; ValueName: ".fpdfproj"; ValueData: "{#Project}"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "FreePDFReader"; ValueData: "{#Capabilities}\Reader\Capabilities"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "FreePDFEditor"; ValueData: "{#Capabilities}\Editor\Capabilities"; Flags: uninsdeletevalue

; Where the apps keep the updates that they download.
[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\Free PDF Suite\updates"; Check: not IsAdminInstallMode

[Run]
; Windows only lets the user choose the default app. These open its settings in the right place.
#define Settings "ms-settings:defaultapps"
Filename: "{#Settings}?registeredAppUser=FreePDFReader"; Description: "{cm:MakeDefault}"; Flags: shellexec nowait postinstall skipifsilent; Check: not IsAdminInstallMode
Filename: "{#Settings}?registeredAppMachine=FreePDFReader"; Description: "{cm:MakeDefault}"; Flags: shellexec nowait postinstall skipifsilent; Check: IsAdminInstallMode
Filename: "{app}\{#Reader}"; Description: "{cm:LaunchProgram,Free PDF Reader}"; Flags: nowait postinstall skipifsilent unchecked
Filename: "{app}\{#Editor}"; Description: "{cm:LaunchProgram,Free PDF Editor}"; Flags: nowait postinstall skipifsilent unchecked

[Code]
{ Removes the libraries of other versions. Those in use stay until the next time. }
procedure CurStepChanged(Step: TSetupStep);
var
  Found: TFindRec;
begin
  if (Step = ssPostInstall) and FindFirst(ExpandConstant('{app}\thumbnails-*.dll'), Found) then
  try
    repeat
      if CompareText(Found.Name, '{#InstalledThumbnails}') <> 0 then
        DeleteFile(ExpandConstant('{app}\') + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;
