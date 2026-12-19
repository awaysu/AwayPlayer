; AwayPlayer (AwayMPEG Player) installer, Inno Setup 6.
;   ISCC /DMyAppVersion=1.0.0 /DSourceDir=<staged files> /DOutputDir=<dist> AwayPlayer.iss
; Per-user install (no administrator rights): {localappdata}\Programs\AwayPlayer.
; Uninstalling keeps the settings in %APPDATA%\AwayMPEG.

#ifndef MyAppVersion
  #error Pass /DMyAppVersion=<version in Cargo.toml>
#endif
#ifndef SourceDir
  #error Pass /DSourceDir=<folder with the staged files>
#endif
#ifndef OutputDir
  #define OutputDir "Output"
#endif

#define MyAppName "AwayPlayer"
#define MyAppURL "https://www.awaysu.cc/software/awayplayer"
#define MyAppExeName "AwayVideoPlayer.exe"

[Setup]
AppId={{8E3D5B17-42C9-4F0A-9B6E-71D2A4C85F30}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Awaysu
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppCopyright=Copyright (c) 2026 Awaysu
VersionInfoVersion={#MyAppVersion}
VersionInfoDescription={#MyAppName} Setup
DefaultDirName={autopf}\AwayPlayer
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=AwayPlayer-Setup-v{#MyAppVersion}
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "chinesetraditional"; MessagesFile: "ChineseTraditional.isl"
Name: "chinesesimplified"; MessagesFile: "ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent
