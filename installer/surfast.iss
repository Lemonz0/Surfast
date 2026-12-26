; Makes the installer, with Inno Setup 6: iscc installer\surfast.iss
; The browser also runs it by itself, without a window, for updates. See src\update.rs.

#ifndef Exe
  #define Exe "..\target\release\surfast.exe"
#endif

[Setup]
AppId={{6C0B8C2E-7A0D-4F0B-9C5B-3E3B5D1F7A42}
AppName=Surfast
AppVersion={#GetStringFileInfo(Exe, "ProductVersion")}
AppVerName=Surfast
AppPublisher=Lemonz0
; Only for this user, so neither the installer nor an update needs an administrator.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Surfast
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
; Exists while the browser is open.
AppMutex=Surfast
SetupMutex=SurfastSetup
; Never closes the browser. An update fails then, and is tried again later.
CloseApplications=no
WizardStyle=modern
SetupIconFile=..\src\icon.ico
UninstallDisplayIcon={app}\surfast.exe
OutputDir=output
OutputBaseFilename=Surfast-Setup
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "surfast.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "License.txt"; Flags: ignoreversion
Source: "output\Third-party licenses.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Surfast"; Filename: "{app}\surfast.exe"
; An update does not bring back an icon that was deleted.
Name: "{autodesktop}\Surfast"; Filename: "{app}\surfast.exe"; Tasks: desktop; Check: not WizardSilent

; Lets the user choose it as the default browser in Windows.
[Registry]
Root: HKA; Subkey: "Software\Classes\SurfastURL"; ValueType: string; ValueData: "Surfast"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SurfastURL"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\SurfastURL\DefaultIcon"; ValueType: string; ValueData: "{app}\surfast.exe,0"
Root: HKA; Subkey: "Software\Classes\SurfastURL\shell\open\command"; ValueType: string; ValueData: """{app}\surfast.exe"" ""%1"""
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast"; ValueType: string; ValueData: "Surfast"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\DefaultIcon"; ValueType: string; ValueData: "{app}\surfast.exe,0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\shell\open\command"; ValueType: string; ValueData: """{app}\surfast.exe"""
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Surfast"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A fast, minimal browser"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\surfast.exe,0"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities\StartMenu"; ValueType: string; ValueName: "StartMenuInternet"; ValueData: "Surfast"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "SurfastURL"
Root: HKA; Subkey: "Software\Clients\StartMenuInternet\Surfast\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "SurfastURL"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Surfast"; ValueData: "Software\Clients\StartMenuInternet\Surfast\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\surfast.exe"; Description: "Open Surfast"; Flags: nowait postinstall skipifsilent

[Code]
// The browser closes itself when an update is asked for there. It comes back also if that failed.
procedure DeinitializeSetup;
var
  Browser: String;
  Error: Integer;
begin
  Browser := ExpandConstant('{param:reopen}');
  if Browser <> '' then
    Exec(Browser, '--reopen', '', SW_SHOWNORMAL, ewNoWait, Error);
end;

// The page engine is a part of Windows 11, but may be missing in Windows 10.
function HasEngine: Boolean;
var
  Version: String;
begin
  Result := (RegQueryStringValue(HKLM32, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version)
      or RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version))
    and (Version <> '') and (Version <> '0.0.0.0');
end;

function InitializeSetup: Boolean;
var
  Error: Integer;
begin
  Result := True;
  if HasEngine then
    Exit;
  Result := False;
  if SuppressibleMsgBox('Surfast needs the WebView2 Runtime of Microsoft, which is missing on this PC. Open its download page? Install it, and then start this installer again.',
      mbConfirmation, MB_YESNO, IDNO) = IDYES then
    ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/consumer/', '', '', SW_SHOWNORMAL, ewNoWait, Error);
end;
