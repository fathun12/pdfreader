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

[Tasks]
Name: "desktopicon"; Description: "Pintasan di desktop"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\PDF Reader"; Filename: "{app}\pdfreader.exe"
Name: "{autodesktop}\PDF Reader"; Filename: "{app}\pdfreader.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\pdfreader.exe"; Description: "Jalankan PDF Reader"; Flags: nowait postinstall skipifsilent