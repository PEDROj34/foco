; Instalador do Foco (Inno Setup 6).
; Gera dist\FocoSetup-<versão>.exe a partir de dist\foco.exe — usa o script installer\build.ps1.

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7C1E4F52-3B8A-4D6E-9F21-6A0D5C3E8B47}
AppName=Foco
AppVersion={#AppVersion}
AppVerName=Foco {#AppVersion}
AppPublisher=Foco
DefaultDirName={autopf}\Foco
DefaultGroupName=Foco
DisableProgramGroupPage=yes
; O Foco corre como administrador (para bloquear sites no ficheiro hosts), por isso instala para todos.
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=FocoSetup-{#AppVersion}
SetupIconFile=..\assets\foco.ico
UninstallDisplayIcon={app}\foco.exe
UninstallDisplayName=Foco
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\Portuguese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\dist\foco.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Foco"; Filename: "{app}\foco.exe"
Name: "{autodesktop}\Foco"; Filename: "{app}\foco.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\foco.exe"; Description: "{cm:LaunchProgram,Foco}"; Flags: nowait postinstall skipifsilent

; Os dados do utilizador (%APPDATA%\Foco) ficam ao desinstalar, como na maioria das apps.
