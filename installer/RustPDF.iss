#define MyAppName "Rust PDF"
#define MyAppVersion "6.2.0"
#define MyAppPublisher "Rust PDF"
#define MyAppExeName "RustPDF.exe"
#define MyAppAssocName "Rust PDF Document"
#define MyAppAssocExt ".pdf"
#define MyAppAssocKey "RustPDF.Document"

[Setup]
AppId={{9A4E7D2C-61B3-4F8A-A9C2-5E1B8D4F3C21}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=RustPDF-Setup-{#MyAppVersion}-x64
SetupIconFile=..\assets\rust-pdf.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
CloseApplications=force
CloseApplicationsFilter=RustPDF.exe
RestartApplications=no
#ifdef SignToolCmd
SignTool=signtool $f
SignedUninstaller=yes
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associatepdf"; Description: "Register Rust PDF in Windows ""Open with"" menu for PDF, PPTX, ODP, DOCX & MD files"; GroupDescription: "File Associations:"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\vendor\pdfium\bin\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\rust-pdf.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\rust-pdf.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\rust-pdf.ico"; Tasks: desktopicon

[Registry]
; Register ProgID for PDF & Presentation files (supports both HKCU and HKLM via HKA)
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}"; ValueType: string; ValueName: ""; ValueData: "{#MyAppAssocName}"; Flags: uninsdeletekey; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\rust-pdf.ico"; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: associatepdf

; Add to OpenWithProgids so Windows shows Rust PDF in "Open with" and Default Apps
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocExt}\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\.pptx\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\.odp\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\.docx\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associatepdf

; Register under RegisteredApplications so users can set Rust PDF as default in Windows Settings
Root: HKA; Subkey: "Software\RustPDF\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#MyAppName}"; Flags: uninsdeletekey; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast, lightweight native PDF & Presentation reader, editor & signer"; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pptx"; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities\FileAssociations"; ValueType: string; ValueName: ".odp"; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities\FileAssociations"; ValueType: string; ValueName: ".docx"; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\RustPDF\Capabilities\FileAssociations"; ValueType: string; ValueName: ".md"; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associatepdf
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#MyAppName}"; ValueData: "Software\RustPDF\Capabilities"; Flags: uninsdeletevalue; Tasks: associatepdf

; App Paths for quick launching from Win+R -> RustPDF
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#MyAppExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait postinstall; Check: IsAutoUpdate

[Code]
function IsAutoUpdate(): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
  begin
    if CompareText(ParamStr(I), '/AUTOUPDATE') = 0 then
    begin
      Result := True;
      Exit;
    end;
  end;
end;
procedure UninstallOldFolioPDF();
var
  UninstallPath: String;
  ResultCode: Integer;
  OldKey: String;
begin
  OldKey := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{8F3B5C1E-92A4-4D6B-B8E1-3C4A7F2D9E10}_is1';

  { Check per-user HKCU installation of FolioPDF }
  if RegQueryStringValue(HKCU, OldKey, 'UninstallString', UninstallPath) then
  begin
    UninstallPath := RemoveQuotes(UninstallPath);
    if FileExists(UninstallPath) then
      Exec(UninstallPath, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;

  { Check all-users HKLM installation of FolioPDF (elevates via UAC if needed) }
  if RegQueryStringValue(HKLM, OldKey, 'UninstallString', UninstallPath) then
  begin
    UninstallPath := RemoveQuotes(UninstallPath);
    if FileExists(UninstallPath) then
    begin
      if IsAdmin then
        Exec(UninstallPath, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, ResultCode)
      else
        ShellExec('runas', UninstallPath, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    UninstallOldFolioPDF();
end;
