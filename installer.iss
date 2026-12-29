#define MyAppName "WindPulse"
#define MyAppVersion "3.5.3"
#define MyAppPublisher "Muhammad Saad Abdullah"
#define MyAppURL "https://github.com/saadabdullah07bd/WindPulse"
#define MyAppExeName "WindPulse.exe"

[Setup]
AppId={{5E1C3782-E7A4-48E6-9E9A-A3D97DF019D2}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
DisableProgramGroupPage=yes
CloseApplications=yes
CloseApplicationsFilter=*.exe,*.dll
RestartApplications=no
LicenseFile=MIT License
OutputDir=output-release
OutputBaseFilename=WindPulseV2.0.Setupx64
SetupIconFile=public\icon.ico
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "rust-release\WindPulse\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "src-cam-service\target\release\windpulse-cam-service.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "vcam-dll\build\Release\windpulse_vcam.dll"; DestDir: "{commonpf64}\WindPulse\vcam"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsAdminInstallMode
Source: "vcam-dll\build\Release\windpulse_vcam_ds.dll"; DestDir: "{commonpf64}\WindPulse\vcam"; Flags: ignoreversion skipifsourcedoesntexist; Check: IsAdminInstallMode
Source: "vcam-dll\build\Release\windpulse_vcam.dll"; DestDir: "{app}\vcam"; Flags: ignoreversion skipifsourcedoesntexist
Source: "vcam-dll\build\Release\windpulse_vcam_ds.dll"; DestDir: "{app}\vcam"; Flags: ignoreversion skipifsourcedoesntexist

[UninstallRun]
Filename: "regsvr32.exe"; Parameters: "/s /u ""{commonpf64}\WindPulse\vcam\windpulse_vcam.dll"""; Flags: runhidden; RunOnceId: "UnregVCamMF"; Check: IsAdminInstallMode
Filename: "regsvr32.exe"; Parameters: "/s /u ""{commonpf64}\WindPulse\vcam\windpulse_vcam_ds.dll"""; Flags: runhidden; RunOnceId: "UnregVCamDS"; Check: IsAdminInstallMode

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command ""try {{ Invoke-WebRequest -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile \""$env:TEMP\WindPulseWV2Setup.exe\"" -UseBasicParsing; Start-Process \""$env:TEMP\WindPulseWV2Setup.exe\"" -ArgumentList '/silent','/install' -Wait; Remove-Item \""$env:TEMP\WindPulseWV2Setup.exe\"" -Force -ErrorAction SilentlyContinue }} catch {{}}"""; Flags: runhidden waituntilterminated; Check: NeedsWebView2Install
Filename: "icacls.exe"; Parameters: """{commonpf64}\WindPulse\vcam"" /grant ""*S-1-5-19:(OI)(CI)(RX)"" ""*S-1-15-2-1:(OI)(CI)(RX)"" ""*S-1-5-32-545:(OI)(CI)(RX)"" /T /Q"; Flags: runhidden waituntilterminated; Check: IsAdminInstallMode
Filename: "regsvr32.exe"; Parameters: "/s /u ""{commonpf64}\WindPulse\vcam\windpulse_vcam_ds.dll"""; Flags: runhidden waituntilterminated; Check: IsAdminInstallMode and IsWin11OrNewer
Filename: "regsvr32.exe"; Parameters: "/s ""{commonpf64}\WindPulse\vcam\windpulse_vcam.dll"""; Flags: runhidden waituntilterminated; Check: IsAdminInstallMode and IsWin11OrNewer
Filename: "regsvr32.exe"; Parameters: "/s ""{commonpf64}\WindPulse\vcam\windpulse_vcam_ds.dll"""; Flags: runhidden waituntilterminated; Check: IsAdminInstallMode and (not IsWin11OrNewer)
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent unchecked runasoriginaluser
Filename: "{app}\{#MyAppExeName}"; Flags: nowait runasoriginaluser; Check: IsAutoUpdateRelaunch

[Code]
function IsWin11OrNewer: Boolean;
var
  Ver: TWindowsVersion;
begin
  GetWindowsVersionEx(Ver);
  Result := (Ver.Major > 10) or ((Ver.Major = 10) and (Ver.Build >= 22000));
end;

function NeedsWebView2Install: Boolean;
var
  Pv: String;
  Found: Boolean;
begin
  Found :=
    (RegQueryStringValue(HKLM32, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Pv) and (Pv <> '')) or
    (RegQueryStringValue(HKLM64, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Pv) and (Pv <> '')) or
    (RegQueryStringValue(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Pv) and (Pv <> ''));
  Result := not Found;
end;

function IsAutoUpdateRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:AUTOUPDATE|0}') = '1';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec('cmd.exe', '/c taskkill /F /IM windpulse-cam-service.exe & taskkill /F /IM scrcpy.exe & taskkill /F /IM adb.exe & net stop FrameServer /y', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := '';
end;
