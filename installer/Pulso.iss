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
UsePreviousAppDir=no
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
  StartupTaskSource = 'Abre o Pulso na bandeja no login da conta configurada pelo instalador.';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  InstallKey = 'Software\Pulso';

function PowerShellLiteral(Value: String): String;
begin
  StringChangeEx(Value, '''', '''''', True);
  Result := '''' + Value + '''';
end;

procedure ConfigureStartupTask(Enable: Boolean);
var
  Script, PowerShell: String;
  ExitCode: Integer;
begin
  Script := '$ErrorActionPreference = ''Stop''; ' +
    '$name = ' + PowerShellLiteral(StartupTaskName) + '; ' +
    '$description = ' + PowerShellLiteral(StartupTaskSource) + '; ' +
    '$exe = ' + PowerShellLiteral(ExpandConstant('{app}\Pulso.exe')) + '; ' +
    '$task = Get-ScheduledTask -TaskPath ''\'' -TaskName $name -ErrorAction SilentlyContinue; ' +
    'if ($task -and ($task.Description -ne $description -or @($task.Actions).Count -ne 1 -or ' +
    '$task.Actions[0].Execute -ne $exe)) { throw ''Existe uma tarefa com o mesmo nome que pertence a outra instalação.'' }; ';
  if Enable then
    Script := Script +
      'if ($task) { Enable-ScheduledTask -InputObject $task | Out-Null } else { ' +
      '$user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value; ' +
      '$action = New-ScheduledTaskAction -Execute $exe -Argument ''--tray'' -WorkingDirectory (Split-Path -Parent $exe); ' +
      '$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user; ' +
      '$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Highest; ' +
      '$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero); ' +
      'Register-ScheduledTask -TaskPath ''\'' -TaskName $name -Description $description ' +
      '-Action $action -Trigger $trigger -Principal $principal -Settings $settings | Out-Null }'
  else
    Script := Script + 'if ($task) { Unregister-ScheduledTask -InputObject $task -Confirm:$false }';

  PowerShell := ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe');
  if not ExecAndLogOutput(PowerShell, '-NoProfile -NonInteractive -Command "' + Script + '"',
    ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ExitCode, nil) then
    RaiseException('Não foi possível abrir o PowerShell do Windows.');
  if ExitCode <> 0 then
    RaiseException('O Agendador de Tarefas retornou o código ' + IntToStr(ExitCode) + '.');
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
  PreviousDirectory: String;
begin
  Log('Configurando a tarefa de início automático do Pulso.');
  ConfigureStartupTask(True);
  if not RegWriteStringValue(HKLM64, InstallKey, 'StartupTask', ExpandConstant('{app}\Pulso.exe')) then begin
    ConfigureStartupTask(False);
    RaiseException('Não foi possível registrar o estado da tarefa.');
  end;
  RemoveRunEntry(ExpandConstant('{app}'));
  if RegQueryStringValue(HKCU, InstallKey, 'InstallDir', PreviousDirectory) then
    RemoveRunEntry(PreviousDirectory);
end;

procedure RemoveStartupTask;
var
  Path: String;
begin
  if not RegQueryStringValue(HKLM64, InstallKey, 'StartupTask', Path) or
     (CompareText(Path, ExpandConstant('{app}\Pulso.exe')) <> 0) then
    Exit;
  ConfigureStartupTask(False);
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
