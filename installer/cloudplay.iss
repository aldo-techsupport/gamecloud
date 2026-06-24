; ============================================================
; CloudPlay - Inno Setup Installer Script
; Creates a Windows installer for CloudPlay
; ============================================================
;
; To use:
; 1. Install Inno Setup: https://jrsoftware.org/isinfo.php
; 2. Open this file in Inno Setup
; 3. Click Build → Compile
; 4. Installer will be in output\ folder

#define MyAppName "CloudPlay"
#define MyAppNameLower "cloudplay"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "CloudPlay"
#define MyAppURL "https://github.com/cloudplay"
#define MyAppExeName "CloudPlay.exe"
#define MyAppDescription "LAN Remote Desktop & Game Streaming"

[Setup]
; NOTE: The value of AppId uniquely identifies this application.
; Do not use the same AppId value for different applications.
AppId={{CLOUDPLAY-2024-LAN-REMOTE-DESKTOP}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
LicenseFile=..\LICENSE
OutputDir=..\output
OutputBaseFilename=CloudPlay-Setup-{#MyAppVersion}
; SetupIconFile=..\res\icon.ico  ; TODO: Add icon later
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
VersionInfoVersion={#MyAppVersion}.0
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppDescription}
VersionInfoCopyright=Copyright © 2024 {#MyAppPublisher}
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "quicklaunchicon"; Description: "{cm:CreateQuickLaunchIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startup"; Description: "Start with Windows"; GroupDescription: "Startup:"; Flags: unchecked
Name: "firewall"; Description: "Add Windows Firewall exception (recommended for LAN)"; GroupDescription: "Network:"; Flags: checkedonce

[Files]
; Main executable
Source: "..\output\CloudPlay.exe"; DestDir: "{app}"; Flags: ignoreversion
; Sciter DLL (required for UI)
Source: "..\output\sciter.dll"; DestDir: "{app}"; Flags: ignoreversion
; Flutter GUI (if built)
Source: "..\output\CloudPlay-Flutter.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
; DLLs
Source: "..\output\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
; Configuration
Source: "..\config\default.toml"; DestDir: "{app}\config"; Flags: ignoreversion
; Sciter UI files
Source: "..\output\src\ui\*"; DestDir: "{app}\src\ui"; Flags: ignoreversion recursesubdirs createallsubdirs
; Resources
Source: "..\output\res\*"; DestDir: "{app}\res"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Dirs]
Name: "{app}\config"
Name: "{app}\logs"
Name: "{userappdata}\CloudPlay"

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon
Name: "{userappdata}\Microsoft\Internet Explorer\Quick Launch\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: quicklaunchicon

[Registry]
; Start with Windows
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "CloudPlay"; ValueData: """{app}\{#MyAppExeName}"" --silent"; Tasks: startup; Flags: uninsdeletevalue

[Run]
; Add firewall exception
Filename: "netsh"; Parameters: "advfirewall firewall add rule name=""CloudPlay"" dir=in action=allow program=""{app}\{#MyAppExeName}"" enable=yes profile=any"; Tasks: firewall; StatusMsg: "Adding Windows Firewall exception..."; Flags: runhidden
Filename: "netsh"; Parameters: "advfirewall firewall add rule name=""CloudPlay"" dir=out action=allow program=""{app}\{#MyAppExeName}"" enable=yes profile=any"; Tasks: firewall; StatusMsg: "Adding Windows Firewall exception..."; Flags: runhidden

; Launch after install
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Remove firewall rules on uninstall
Filename: "netsh"; Parameters: "advfirewall firewall delete rule name=""CloudPlay"""; Flags: runhidden

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
Type: filesandordirs; Name: "{userappdata}\CloudPlay"

[Code]
// Check if CloudPlay is already running
function InitializeSetup(): Boolean;
var
  ResultCode: Integer;
begin
  Result := True;
  // Try to check if app is running
  if ShellExec('', 'tasklist', '/FI "IMAGENAME eq CloudPlay.exe"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    // If running, warn user
    if ResultCode = 0 then
    begin
      if MsgBox('CloudPlay is currently running. The installer needs to close it to continue.' + #13#10 + #13#10 + 'Close CloudPlay and continue?', mbConfirmation, MB_YESNO) = IDYES then
      begin
        ShellExec('', 'taskkill', '/F /IM CloudPlay.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
        Sleep(1000);
        Result := True;
      end
      else
        Result := False;
    end;
  end;
end;

// Create default config on first install
procedure CurStepChanged(CurStep: TSetupStep);
var
  ConfigDir: String;
  ConfigFile: String;
begin
  if CurStep = ssPostInstall then
  begin
    ConfigDir := ExpandConstant('{userappdata}\CloudPlay');
    ConfigFile := ConfigDir + '\config.toml';
    
    if not FileExists(ConfigFile) then
    begin
      ForceDirectories(ConfigDir);
      SaveStringToFile(ConfigFile, 
        '# CloudPlay Configuration' + #13#10 +
        '# Auto-generated on first install' + #13#10 + #13#10 +
        '[network]' + #13#10 +
        'rendezvous_server = "auto"' + #13#10 +
        'relay_server = "auto"' + #13#10 + #13#10 +
        '[video]' + #13#10 +
        'codec_preferred = "h264"' + #13#10 +
        'quality = 80' + #13#10 + #13#10 +
        '[input]' + #13#10 +
        'enable_keyboard = true' + #13#10 +
        'enable_mouse = true' + #13#10 +
        'enable_gamepad = true' + #13#10 + #13#10 +
        '[security]' + #13#10 +
        'encryption = true', False);
    end;
  end;
end;
