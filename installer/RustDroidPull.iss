; Inno Setup script: per-user install (no admin prompt) into %LOCALAPPDATA%\Programs\RustDroidPull.
; Build: iscc /DAppVersion=0.2.0 installer\RustDroidPull.iss  ->  target\installer\RustDroidPull-0.2.0-setup.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; AppId identifies the app for upgrades and uninstall; never change it.
AppId={{CEBB2846-4EFF-4835-B08D-FAD0E953A369}
AppName=RustDroidPull
AppVersion={#AppVersion}
AppPublisher=Sander972
AppPublisherURL=https://github.com/Sander972/rust-droid-pull
AppSupportURL=https://github.com/Sander972/rust-droid-pull/issues
AppUpdatesURL=https://github.com/Sander972/rust-droid-pull/releases
DefaultDirName={autopf}\RustDroidPull
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=RustDroidPull-{#AppVersion}-setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\RustDroidPull.exe
UninstallDisplayName=RustDroidPull
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\RustDroidPull.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\RustDroidPull"; Filename: "{app}\RustDroidPull.exe"
Name: "{autodesktop}\RustDroidPull"; Filename: "{app}\RustDroidPull.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\RustDroidPull.exe"; Description: "{cm:LaunchProgram,RustDroidPull}"; Flags: nowait postinstall skipifsilent
