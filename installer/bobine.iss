; Windows installer for Bobine (Inno Setup 6). Built by the CI: ISCC /DAppVersion=x.y.z installer\bobine.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{77D07261-044B-4E57-B847-84504E39F3FB}
AppName=Bobine
AppVersion={#AppVersion}
AppVerName=Bobine {#AppVersion}
AppPublisher=Bobine
DefaultDirName={autopf}\Bobine
DefaultGroupName=Bobine
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=bobine-installation-windows-x86_64
SetupIconFile=..\assets\icon\bobine.ico
UninstallDisplayIcon={app}\bobine.exe
UninstallDisplayName=Bobine
ChangesAssociations=yes
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Automatic updates run this installer silently while Bobine closes.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer une icône sur le bureau"; GroupDescription: "Icônes :"

[Files]
Source: "..\target\release\bobine.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\fonts\*.txt"; DestDir: "{app}\licences"; Flags: ignoreversion
Source: "..\assets\emoji\LICENSE-GRAPHICS.txt"; DestDir: "{app}\licences"; DestName: "twemoji-LICENSE-GRAPHICS.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\Bobine"; Filename: "{app}\bobine.exe"
Name: "{group}\Désinstaller Bobine"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Bobine"; Filename: "{app}\bobine.exe"; Tasks: desktopicon

[Registry]
; Double-clicking a .bobine project opens it in Bobine.
Root: HKA; Subkey: "Software\Classes\.bobine"; ValueType: string; ValueName: ""; ValueData: "Bobine.Projet"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Bobine.Projet"; ValueType: string; ValueName: ""; ValueData: "Projet Bobine"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Bobine.Projet\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\bobine.exe,0"
Root: HKA; Subkey: "Software\Classes\Bobine.Projet\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\bobine.exe"" ""%1"""

[Run]
Filename: "{app}\bobine.exe"; Description: "Lancer Bobine (FFmpeg s'installera tout seul au premier lancement)"; Flags: nowait postinstall skipifsilent
; After an automatic update ("Mettre à jour" button), start the new version.
Filename: "{app}\bobine.exe"; Flags: nowait; Check: Relaunch

[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\Bobine\ffmpeg"

[Code]
function Relaunch: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELANCE|non}') = 'oui');
end;
