use std::{fmt, fs, io, path::PathBuf};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const SELECT: usize = 0;
pub const TOGGLE: usize = 1;
pub const EXIT: usize = 2;
pub const BENCHMARK: usize = 3;
pub const ACTIONS: usize = 4;
const MODIFIERS: u32 = MOD_CONTROL | MOD_ALT | MOD_SHIFT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    modifiers: u32,
    key: u32,
}

const fn default_chord(key: u16) -> Chord {
    Chord {
        modifiers: MOD_CONTROL | MOD_SHIFT,
        key: key as u32,
    }
}

pub const DEFAULTS: [Chord; ACTIONS] = [
    default_chord(VK_F8),
    default_chord(VK_F10),
    default_chord(VK_F11),
    default_chord(VK_F9),
];

impl Chord {
    fn validated(modifiers: u32, key: u32) -> Option<Self> {
        let chord = Self { modifiers, key };
        (modifiers != 0 && modifiers & !MODIFIERS == 0 && chord.key_name().is_some())
            .then_some(chord)
    }

    pub fn from_key(key: u32) -> Option<Self> {
        let mut modifiers = 0;
        for (flag, code) in [
            (MOD_CONTROL, VK_CONTROL),
            (MOD_ALT, VK_MENU),
            (MOD_SHIFT, VK_SHIFT),
        ] {
            if unsafe { GetKeyState(i32::from(code)) } < 0 {
                modifiers |= flag;
            }
        }
        if [VK_LWIN, VK_RWIN]
            .into_iter()
            .any(|code| unsafe { GetKeyState(i32::from(code)) } < 0)
        {
            return None;
        }
        Self::validated(modifiers, key)
    }

    fn key_name(self) -> Option<String> {
        match self.key {
            0x30..=0x39 | 0x41..=0x5a => Some((self.key as u8 as char).to_string()),
            0x70..=0x87 if self.key != u32::from(VK_F12) => Some(format!("F{}", self.key - 0x6f)),
            _ => None,
        }
    }

    fn register(self, window: HWND, id: i32) -> Result<(), String> {
        if unsafe { RegisterHotKey(window, id, self.modifiers | MOD_NOREPEAT, self.key) } == 0 {
            return Err(format!(
                "O Windows não conseguiu reservar {self}. Escolha outro atalho."
            ));
        }
        Ok(())
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, label) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
        ] {
            if self.modifiers & flag != 0 {
                write!(output, "{label} + ")?;
            }
        }
        output.write_str(&self.key_name().ok_or(fmt::Error)?)
    }
}

pub struct Hotkeys {
    window: HWND,
    desired: [Chord; ACTIONS],
    registered: [Option<i32>; ACTIONS],
}

impl Hotkeys {
    pub fn open(window: HWND) -> Self {
        let desired = config_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| parse_config(&text))
            .unwrap_or(DEFAULTS);
        let registered = std::array::from_fn(|action| {
            let id = action as i32 + 1;
            desired[action].register(window, id).ok().map(|()| id)
        });
        Self {
            window,
            desired,
            registered,
        }
    }

    pub fn labels(&self) -> [String; ACTIONS] {
        std::array::from_fn(|action| {
            let suffix = if self.registered[action].is_some() {
                ""
            } else {
                " · indisponível"
            };
            format!("{}{suffix}", self.desired[action])
        })
    }

    pub fn chord(&self, action: usize) -> Chord {
        self.desired[action]
    }

    pub fn action(&self, id: usize) -> Option<usize> {
        self.registered
            .iter()
            .position(|entry| *entry == Some(id as i32))
    }

    pub fn change(&mut self, action: usize, chord: Chord) -> Result<(), String> {
        let mut next = self.desired;
        next[action] = chord;
        self.apply(next, Some(action), save).map(|_| ())
    }

    pub fn reset(&mut self) -> Result<Vec<Chord>, String> {
        self.apply(DEFAULTS, None, save)
    }

    fn apply(
        &mut self,
        next: [Chord; ACTIONS],
        edited: Option<usize>,
        persist: impl FnOnce([Chord; ACTIONS]) -> io::Result<()>,
    ) -> Result<Vec<Chord>, String> {
        if !unique(&next) {
            return Err("Essa combinação já está em uso por outra ação do Pulso.".into());
        }
        let mut retained = [None; ACTIONS];
        let mut added = Vec::new();
        let mut unavailable = Vec::new();
        for (action, chord) in next.into_iter().enumerate() {
            if self.registered[action].is_none()
                && chord == self.desired[action]
                && edited.is_some_and(|edited| edited != action)
            {
                continue;
            }
            if let Some(id) = self
                .desired
                .iter()
                .zip(self.registered)
                .find_map(|(previous, id)| (*previous == chord).then_some(id).flatten())
            {
                retained[action] = Some(id);
                continue;
            }
            let id = (1..=2 * ACTIONS as i32)
                .find(|id| !self.registered.contains(&Some(*id)) && !added.contains(id))
                .expect("one ID per prior and proposed shortcut");
            if let Err(error) = chord.register(self.window, id) {
                if edited.is_none() {
                    unavailable.push(chord);
                    continue;
                }
                for id in added {
                    self.unregister(id);
                }
                return Err(error);
            }
            added.push(id);
            retained[action] = Some(id);
        }
        if let Err(error) = persist(next) {
            for id in added {
                self.unregister(id);
            }
            return Err(format!("Não foi possível salvar os atalhos. {error}"));
        }
        for id in self.registered.into_iter().flatten() {
            if !retained.contains(&Some(id)) {
                self.unregister(id);
            }
        }
        self.desired = next;
        self.registered = retained;
        Ok(unavailable)
    }

    fn unregister(&self, id: i32) {
        unsafe { UnregisterHotKey(self.window, id) };
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        for id in self.registered.into_iter().flatten() {
            self.unregister(id);
        }
    }
}

fn unique(chords: &[Chord; ACTIONS]) -> bool {
    chords
        .iter()
        .enumerate()
        .all(|(index, chord)| !chords[..index].contains(chord))
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("Pulso/atalhos.ini"))
}

fn parse_config(text: &str) -> Option<[Chord; ACTIONS]> {
    let mut lines = text.lines();
    let parse = |line: &str| {
        let (modifiers, key) = line.split_once(',')?;
        Chord::validated(modifiers.parse().ok()?, key.parse().ok()?)
    };
    let mut chords = DEFAULTS;
    for action in [SELECT, TOGGLE, EXIT] {
        chords[action] = parse(lines.next()?)?;
    }
    chords[BENCHMARK] = match lines.next() {
        Some(line) => parse(line)?,
        None => [VK_F9, VK_F7, VK_F6, VK_F5]
            .into_iter()
            .map(default_chord)
            .find(|chord| !chords[..BENCHMARK].contains(chord))?,
    };
    (lines.next().is_none() && unique(&chords)).then_some(chords)
}

fn save(chords: [Chord; ACTIONS]) -> io::Result<()> {
    let path = config_path().ok_or(io::Error::new(
        io::ErrorKind::NotFound,
        "LOCALAPPDATA indisponível",
    ))?;
    fs::create_dir_all(path.parent().expect("pasta Pulso"))?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let text: String = chords
        .iter()
        .map(|chord| format!("{},{}\n", chord.modifiers, chord.key))
        .collect();
    let result = fs::write(&temp, text).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_occupied_default_does_not_rollback_other_hotkeys() {
        let chosen = [VK_F17, VK_F18, VK_F19, VK_F20].map(default_chord);
        let mut external = Hotkeys {
            window: std::ptr::null_mut(),
            desired: chosen,
            registered: [Some(500), None, None, None],
        };
        if chosen[0].register(external.window, 500).is_err() {
            external.registered[0] = None;
        }
        let mut hotkeys = Hotkeys {
            window: std::ptr::null_mut(),
            desired: DEFAULTS,
            registered: [None; ACTIONS],
        };
        let unavailable = hotkeys
            .apply(chosen, None, |saved| {
                assert_eq!(saved, chosen);
                Ok(())
            })
            .unwrap();
        assert!(unavailable.contains(&chosen[0]));
        assert_eq!(hotkeys.registered[0], None);
        assert!(hotkeys.registered[1..].iter().any(Option::is_some));
    }

    #[test]
    fn settings_reject_duplicate_reserved_and_unmodified_keys() {
        assert_eq!(
            parse_config(
                "6,119
6,121
6,122
"
            ),
            Some(DEFAULTS)
        );
        assert_eq!(
            parse_config(
                "6,119
6,119
6,122
"
            ),
            None
        );
        assert_eq!(
            parse_config(
                "6,119
6,123
6,122
"
            ),
            None
        );
        assert_eq!(
            parse_config(
                "0,119
6,121
6,122
"
            ),
            None
        );
    }
}
