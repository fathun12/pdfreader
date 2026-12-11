#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #error SourceDir belum diatur
#endif

[Setup]
AppId={{B6C2D7E1-4F3A-4C58-9E21-7A5D0B8F3C46}
AppName=PDF Reader
AppVersion={#AppVersion}
DefaultDirName={autopf}\PDF Reader
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputBaseFilename=pdfreader-setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\pdfreader.exe
SetupIconFile=..\assets\app.ico
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "Pintasan di desktop"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Registry]
Root: HKA; Subkey: "Software\Classes\PdfReader.Document"; ValueType: string; ValueName: ""; ValueData: "Dokumen PDF"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\PdfReader.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\pdfreader.exe,0"
Root: HKA; Subkey: "Software\Classes\PdfReader.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\pdfreader.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "PdfReader.Document"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\pdfreader.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "PDF Reader"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\pdfreader.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\pdfreader.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\pdfreader.exe"" ""%1"""

[Icons]
Name: "{autoprograms}\PDF Reader"; Filename: "{app}\pdfreader.exe"
Name: "{autodesktop}\PDF Reader"; Filename: "{app}\pdfreader.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\pdfreader.exe"; Description: "Jalankan PDF Reader"; Flags: nowait postinstall skipifsilent