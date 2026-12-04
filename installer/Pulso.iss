#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef SourceDir
  #error SourceDir is required
#endif
#ifndef DistDir
  #error DistDir is required
#endif
#ifndef IconPath
  #error IconPath is required
#endif

[Setup]
AppId={{907FB852-46C4-409E-9ACA-DFBAC8B558C7}
AppName=Pulso
AppVersion={#AppVersion}
AppPublisher=Pulso
AppPublisherURL=https://github.com/dhvjg5cd4v-oss/Pulso
DefaultDirName={localappdata}\Programs\Pulso
DefaultGroupName=Pulso
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
AppMutex=Local\Pulso.Instance
OutputDir={#DistDir}
OutputBaseFilename=Pulso-{#AppVersion}-Windows-x64-Setup
SetupIconFile={#IconPath}
UninstallDisplayIcon={app}\Pulso.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "Criar atalho na área de trabalho"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Pulso"; Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Pulso"; Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Pulso"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"; Description: "Abrir o Pulso"; Flags: shellexec postinstall skipifsilent runasoriginaluser

[UninstallDelete]
Type: files; Name: "{app}\dependencias\PresentMon.exe"
Type: filesandordirs; Name: "{app}\dependencias\LibreHardwareMonitor"
Type: dirifempty; Name: "{app}\dependencias"

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  StartupValue: String;
begin
  if (Step = usUninstall) and
     RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Pulso', StartupValue) and
     (CompareText(StartupValue, ExpandConstant('"{app}\Pulso.exe" --tray')) = 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Pulso');
end;
