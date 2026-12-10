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
DefaultDirName={commonpf}\Pulso
DefaultGroupName=Pulso
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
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
Name: "elevatedstartup"; Description: "Iniciar o Pulso como administrador ao entrar no Windows"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "\Preparar.cmd,\Preparar.ps1,\Demonstracao.cmd,\codigo-fonte\*"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Pulso"; Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Pulso"; Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
Root: HKLM64; Subkey: "Software\Pulso"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletevalue uninsdeletekeyifempty

[InstallDelete]
Type: files; Name: "{app}\Preparar.cmd"
Type: files; Name: "{app}\Preparar.ps1"
Type: files; Name: "{app}\Demonstracao.cmd"

[Run]
Filename: "{app}\Pulso.exe"; WorkingDir: "{app}"; Description: "Abrir o Pulso"; Flags: shellexec postinstall skipifsilent runasoriginaluser

[UninstallDelete]
Type: files; Name: "{app}\dependencias\PresentMon.exe"
Type: filesandordirs; Name: "{app}\dependencias\LibreHardwareMonitor"
Type: dirifempty; Name: "{app}\dependencias"

[Code]
const
  StartupTaskName = 'Pulso - Iniciar como administrador';
  StartupTaskSource = 'Pulso.Setup';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  InstallKey = 'Software\Pulso';

function StartupFolder(var Scheduler: Variant): Variant;
begin
  Scheduler := CreateOleObject('Schedule.Service');
  Scheduler.Connect();
  Result := Scheduler.GetFolder('\');
end;

function ReadStartupTask(Folder: Variant; var Task: Variant): Boolean;
begin
  try
    Task := Folder.GetTask(StartupTaskName);
    Result := True;
  except
    Result := False;
  end;
end;

function IsPulsoTask(Task: Variant): Boolean;
var
  Definition, Actions, Registration, Action: Variant;
begin
  Definition := Task.Definition;
  Actions := Definition.Actions;
  Registration := Definition.RegistrationInfo;
  Result := False;
  if (Registration.Source <> StartupTaskSource) or (Actions.Count <> 1) then
    Exit;
  Action := Actions.Item(1);
  Result := CompareText(Action.Path, ExpandConstant('{app}\Pulso.exe')) = 0;
end;

procedure RemoveRunEntry(Directory: String);
var
  Value: String;
begin
  if (Directory <> '') and RegQueryStringValue(HKCU, RunKey, 'Pulso', Value) and
     (CompareText(Value, '"' + Directory + '\Pulso.exe" --tray') = 0) then
    RegDeleteValue(HKCU, RunKey, 'Pulso');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if WizardIsTaskSelected('elevatedstartup') and
     (CompareText(ExpandConstant('{app}'), ExpandConstant('{commonpf}\Pulso')) <> 0) then
    Result := 'A inicialização como administrador usa a instalação padrão em Program Files\Pulso.';
end;

procedure RegisterStartupTask;
var
  Scheduler, Folder, Task, Definition, Registration, Principal, Settings, Triggers, Trigger, Actions, Action: Variant;
  Account, Domain, PreviousDirectory: String;
begin
  Log('Configurando a tarefa de início automático do Pulso.');
  Folder := StartupFolder(Scheduler);
  if ReadStartupTask(Folder, Task) then begin
    if not IsPulsoTask(Task) then
      RaiseException('Já existe uma tarefa com o mesmo nome que pertence a outra instalação.');
    Task.Enabled := True;
  end else begin
    Domain := Scheduler.ConnectedDomain;
    Account := Scheduler.ConnectedUser;
    if Domain <> '' then
      Account := Domain + '\' + Account;
    Definition := Scheduler.NewTask(0);
    Registration := Definition.RegistrationInfo;
    Registration.Source := StartupTaskSource;
    Registration.Description := 'Abre o Pulso na bandeja no login da conta configurada.';
    Principal := Definition.Principal;
    Principal.UserId := Account;
    Principal.LogonType := 3; { TASK_LOGON_INTERACTIVE_TOKEN }
    Principal.RunLevel := 1; { TASK_RUNLEVEL_HIGHEST }
    Settings := Definition.Settings;
    Settings.DisallowStartIfOnBatteries := False;
    Settings.StopIfGoingOnBatteries := False;
    Settings.ExecutionTimeLimit := 'PT0S';
    Triggers := Definition.Triggers;
    Trigger := Triggers.Create(9); { TASK_TRIGGER_LOGON }
    Trigger.UserId := Account;
    Actions := Definition.Actions;
    Action := Actions.Create(0); { TASK_ACTION_EXEC }
    Action.Path := ExpandConstant('{app}\Pulso.exe');
    Action.Arguments := '--tray';
    Action.WorkingDirectory := ExpandConstant('{app}');
    Task := Folder.RegisterTaskDefinition(StartupTaskName, Definition, 2, Account, '', 3, '');
  end;
  Log('Tarefa de início automático do Pulso registrada.');
  if not RegWriteStringValue(HKLM64, InstallKey, 'StartupTask', ExpandConstant('{app}\Pulso.exe')) then
    RaiseException('Não foi possível registrar o estado da tarefa.');
  RemoveRunEntry(ExpandConstant('{app}'));
  if RegQueryStringValue(HKCU, InstallKey, 'InstallDir', PreviousDirectory) then
    RemoveRunEntry(PreviousDirectory);
end;

procedure RemoveStartupTask;
var
  Scheduler, Folder, Task: Variant;
  Path: String;
begin
  if not RegQueryStringValue(HKLM64, InstallKey, 'StartupTask', Path) or
     (CompareText(Path, ExpandConstant('{app}\Pulso.exe')) <> 0) then
    Exit;
  Folder := StartupFolder(Scheduler);
  if ReadStartupTask(Folder, Task) then
    if IsPulsoTask(Task) then
      Folder.DeleteTask(StartupTaskName, 0);
  RegDeleteValue(HKLM64, InstallKey, 'StartupTask');
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step <> ssPostInstall then
    Exit;
  try
    if WizardIsTaskSelected('elevatedstartup') then
      RegisterStartupTask
    else if not WizardSilent then
      RemoveStartupTask;
  except
    Log('Falha ao configurar a tarefa do Pulso. ' + GetExceptionMessage);
    SuppressibleMsgBox('Não foi possível configurar o início automático do Pulso. ' +
      GetExceptionMessage, mbError, MB_OK, IDOK);
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then begin
    try
      RemoveStartupTask;
    except
      Log('Falha ao remover a tarefa do Pulso. ' + GetExceptionMessage);
      SuppressibleMsgBox('Não foi possível remover a tarefa do Pulso. ' +
        GetExceptionMessage, mbError, MB_OK, IDOK);
    end;
    RemoveRunEntry(ExpandConstant('{app}'));
  end;
end;
