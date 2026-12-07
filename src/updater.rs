use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

pub enum UpdateEvent {
    Available(String),
    Ready(String),
    Current,
    Error(String),
}

pub struct Update {
    events: Receiver<UpdateEvent>,
    input: ChildStdin,
}

impl Update {
    pub fn start(root: &Path, demo: bool) -> Result<Self, String> {
        Self::launch(root, demo, false)
    }

    pub fn check(root: &Path) -> Result<Self, String> {
        Self::launch(root, false, true)
    }

    fn launch(root: &Path, demo: bool, check_only: bool) -> Result<Self, String> {
        let powershell =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("Pasta do Windows indisponível.")?)
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let script = root.join("Atualizar.ps1");
        if !script.is_file() {
            return Err(
                "Atualizar.ps1 não foi encontrado. Extraia o ZIP completo do Pulso.".into(),
            );
        }
        let mut command = Command::new(powershell);
        command
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .args([
                "-CurrentVersion",
                env!("CARGO_PKG_VERSION"),
                "-ParentPid",
                &std::process::id().to_string(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if demo {
            command.arg("-Demo");
        }
        if check_only {
            command.arg("-CheckOnly");
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Não foi possível iniciar o atualizador. {e}"))?;
        let input = child.stdin.take().expect("entrada configurada");
        let output = child.stdout.take().expect("saída configurada");
        let (sender, events) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let mut fields = line.splitn(3, '|');
                let event = match (fields.next(), fields.next(), fields.next()) {
                    (Some("PULSO"), Some("available"), Some(version)) => {
                        UpdateEvent::Available(version.to_owned())
                    }
                    (Some("PULSO"), Some("ready"), Some(version)) => {
                        UpdateEvent::Ready(version.to_owned())
                    }
                    (Some("PULSO"), Some("current"), _) => UpdateEvent::Current,
                    (Some("PULSO"), Some("error"), Some(reason)) => {
                        UpdateEvent::Error(reason.to_owned())
                    }
                    _ => continue,
                };
                // Keep draining after the window closes so a confirmed install can finish.
                let _ = sender.send(event);
            }
            let _ = child.wait();
        });
        Ok(Self { events, input })
    }

    pub fn poll(&self) -> Option<UpdateEvent> {
        match self.events.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Disconnected) => Some(UpdateEvent::Error(
                "O atualizador foi encerrado antes de responder.".into(),
            )),
            Err(TryRecvError::Empty) => None,
        }
    }

    pub fn confirm(&mut self) -> std::io::Result<()> {
        self.input.write_all(b"install\r\n")
    }
}
