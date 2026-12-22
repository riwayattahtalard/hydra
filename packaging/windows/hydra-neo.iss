; Dev-OS fork: the Windows installer of Marelle (Inno Setup 6). The app was
; Hydra Neo: its AppId, folder and exe name stay, so Marelle installs over it
; and keeps the data, the login item and the updates.
; Built by tools/package/installer-windows.ps1 from the release folder that
; package-windows.ps1 makes. Per-user install, no admin rights.
;
; The Start menu shortcut carries the windows' AppUserModel ID
; (gg.hydralauncher.neo, services/taskbar_identity), so the taskbar shows
; Marelle's icon and groups its windows.

#ifndef SourceDir
  #error SourceDir (the package's Hydra folder) is required
#endif
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={{6B2E3C1A-9F4D-4E8B-A5C7-D3F0E1B2A4C9}
AppName=Marelle
AppVersion={#AppVersion}
AppVerName=Marelle {#AppVersion}
AppPublisher=Marelle (Dev-OS, a Hydra fork)
DefaultDirName={localappdata}\Programs\Hydra Neo
DefaultGroupName=Marelle
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Marelle-{#AppVersion}-setup
SetupIconFile={#SourceDir}\..\..\..\..\crates\hydra-gpui\resources\marelle.ico
UninstallDisplayIcon={app}\Hydra Neo.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

; the shortcuts under the old name
[InstallDelete]
Type: files; Name: "{autoprograms}\Hydra Neo.lnk"
Type: files; Name: "{autodesktop}\Hydra Neo.lnk"

[Icons]
Name: "{autoprograms}\Marelle"; Filename: "{app}\Hydra Neo.exe"; AppUserModelID: "gg.hydralauncher.neo"
Name: "{autodesktop}\Marelle"; Filename: "{app}\Hydra Neo.exe"; AppUserModelID: "gg.hydralauncher.neo"; Tasks: desktopicon

[Run]
Filename: "{app}\Hydra Neo.exe"; Description: "{cm:LaunchProgram,Marelle}"; Flags: nowait postinstall skipifsilent
