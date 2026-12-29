#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{9B2D8E6F-4E57-4A2A-8C91-3D2E5A9F1C40}
AppName=Riceland
AppVersion={#AppVersion}
AppPublisher=ShabbaOps
AppPublisherURL=https://github.com/ShabbaOps/riceland
AppSupportURL=https://github.com/ShabbaOps/riceland/issues
DefaultDirName={autopf}\Riceland
DefaultGroupName=Riceland
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Riceland-{#AppVersion}-Setup-x64
SetupIconFile=..\assets\riceland.ico
UninstallDisplayIcon={app}\riceland.ico
UninstallDisplayName=Riceland
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Launch Riceland when Windows starts"; GroupDescription: "Startup:"
Name: "desktopicon"; Description: "Create a Desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{group}\Riceland Settings.lnk"

[Files]
Source: "..\target\release\riceland.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\riceland-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\riceland.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Riceland"; Filename: "{app}\riceland.exe"; WorkingDir: "{app}"; IconFilename: "{app}\riceland.ico"
Name: "{group}\Riceland Studio"; Filename: "{app}\riceland-settings.exe"; WorkingDir: "{app}"; IconFilename: "{app}\riceland.ico"
Name: "{group}\Restore Windows Taskbar"; Filename: "{app}\riceland.exe"; Parameters: "--restore-taskbar"; WorkingDir: "{app}"; IconFilename: "{app}\riceland.ico"
Name: "{group}\Uninstall Riceland"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Riceland"; Filename: "{app}\riceland.exe"; WorkingDir: "{app}"; IconFilename: "{app}\riceland.ico"; Tasks: desktopicon
Name: "{userstartup}\Riceland"; Filename: "{app}\riceland.exe"; WorkingDir: "{app}"; IconFilename: "{app}\riceland.ico"; Tasks: startup

[Run]
Filename: "{app}\riceland.exe"; Description: "Launch Riceland now"; Flags: nowait postinstall skipifsilent
Filename: "{app}\riceland.exe"; Parameters: "--restarting"; Flags: nowait skipifnotsilent

[Code]
procedure StopRicelandProcesses();
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM riceland.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM riceland-settings.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRicelandProcesses();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
  DockExe: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopRicelandProcesses();
    DockExe := ExpandConstant('{app}\riceland.exe');
    if FileExists(DockExe) then
    begin
      Exec(DockExe, '--restore-taskbar', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
  end;
end;
