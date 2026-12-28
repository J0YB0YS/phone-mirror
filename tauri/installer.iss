; Phone Mirror installer (Rust version). Installs for this user, no admin needed.
#ifndef AppVer
  #define AppVer "2.0.0"
#endif

[Setup]
AppId={{7C1D4E2A-91B3-4F60-A8D5-2E6F0B9C4A11}
AppName=Phone Mirror
AppVersion={#AppVer}
AppVerName=Phone Mirror {#AppVer}
AppPublisher=Hooman
DefaultDirName={localappdata}\Programs\Phone Mirror
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=PhoneMirror-Setup
SetupIconFile=icons\icon.ico
UninstallDisplayIcon={app}\Phone Mirror.exe
UninstallDisplayName=Phone Mirror
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Tasks]
Name: "desktopicon"; Description: "Add a desktop icon"; GroupDescription: "Shortcuts:"

[InstallDelete]
; the old (Electron) version's files
Type: filesandordirs; Name: "{app}\resources"
Type: filesandordirs; Name: "{app}\locales"
Type: files; Name: "{app}\*.pak"
Type: files; Name: "{app}\*.dll"
Type: files; Name: "{app}\*.bin"
Type: files; Name: "{app}\*.dat"
Type: files; Name: "{app}\*.json"
Type: files; Name: "{app}\LICENSE*"
Type: files; Name: "{app}\vk_swiftshader_icd.json"

[Files]
Source: "..\stage\Phone Mirror.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\stage\scrcpy\*"; DestDir: "{app}\scrcpy"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\stage\iphone\*"; DestDir: "{app}\iphone"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Phone Mirror"; Filename: "{app}\Phone Mirror.exe"; AppUserModelID: "dev.hooman.phonemirror"
Name: "{autodesktop}\Phone Mirror"; Filename: "{app}\Phone Mirror.exe"; Tasks: desktopicon; AppUserModelID: "dev.hooman.phonemirror"

[Run]
Filename: "{app}\Phone Mirror.exe"; Description: "Open Phone Mirror"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
procedure CloseApp();
var R: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM "Phone Mirror.exe"', '', SW_HIDE, ewWaitUntilTerminated, R);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM scrcpy.exe', '', SW_HIDE, ewWaitUntilTerminated, R);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM pm-iphone.exe', '', SW_HIDE, ewWaitUntilTerminated, R);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM airplay-bridge.exe', '', SW_HIDE, ewWaitUntilTerminated, R);
  Exec(ExpandConstant('{app}\scrcpy\adb.exe'), 'kill-server', '', SW_HIDE, ewWaitUntilTerminated, R);
  Sleep(600);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseApp();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseApp();
  Result := True;
end;
