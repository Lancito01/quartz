; Makes quartz-setup.exe out of target\release\quartz.exe: iscc /DVersion=0.1.7 installer\quartz.iss
; For one user, so it never asks for an administrator. Settings in ~\.quartz stay when it's uninstalled.
#ifndef Version
  #define Version "0.1.0"
#endif

[Setup]
AppId={{7C6E4B52-0D3F-4A0B-9C0E-5B1D2F6A8E31}
AppName=Quartz
AppVersion={#Version}
VersionInfoVersion={#Version}
AppPublisher=Lancito01
AppPublisherURL=https://github.com/Lancito01/quartz
AppSupportURL=https://github.com/Lancito01/quartz/issues
DefaultDirName={localappdata}\Programs\Quartz
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
LicenseFile=..\LICENSE
SetupIconFile=..\assets\logo.ico
UninstallDisplayIcon={app}\quartz.exe
OutputDir=..\target\installer
OutputBaseFilename=quartz-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Files]
Source: "..\target\release\quartz.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\*-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Quartz"; Filename: "{app}\quartz.exe"

[Run]
Filename: "{app}\quartz.exe"; Description: "Start Quartz"; Flags: nowait postinstall skipifsilent

; What an update leaves: the version before it, and one that wasn't finished.
[UninstallDelete]
Type: files; Name: "{app}\quartz.old.exe"
Type: files; Name: "{app}\quartz.new.exe"

[Code]
{ A bar that runs keeps its file from being replaced. }
procedure QuitQuartz;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\quartz.exe')) then
  begin
    Exec(ExpandConstant('{app}\quartz.exe'), 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Sleep(500);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  QuitQuartz;
  Result := '';
end;

{ Starting with Windows is switched on in Quartz itself, so it's only taken away if it's this copy that starts. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Line: String;
begin
  if Step <> usUninstall then
    exit;
  QuitQuartz;
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Quartz', Line)
    and (Pos(Lowercase(ExpandConstant('{app}\quartz.exe')), Lowercase(Line)) > 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Quartz');
end;
