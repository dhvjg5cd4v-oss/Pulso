use crate::overlay::rgb;
use std::fs;
use std::io;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::COLORREF;

pub const COLORS: [(&str, COLORREF); 4] = [
    ("Menta", rgb(138, 234, 211)),
    ("Lavanda", rgb(201, 181, 255)),
    ("Azul", rgb(152, 205, 255)),
    ("Pêssego", rgb(255, 189, 158)),
];

pub const FONTS: [&str; 3] = ["Segoe UI", "Arial", "Consolas"];

#[derive(Clone, Copy, Debug, Default)]
pub struct Appearance {
    pub color: usize,
    pub font: usize,
}

impl Appearance {
    pub fn accent(self) -> COLORREF {
        COLORS[self.color].1
    }

    pub fn family(self) -> &'static str {
        FONTS[self.font]
    }

    pub fn load() -> Self {
        let mut settings = Self::default();
        if let Some(text) = Self::path().and_then(|path| fs::read_to_string(path).ok()) {
            for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
                let Ok(index) = value.trim().parse::<usize>() else {
                    continue;
                };
                match key.trim() {
                    "cor" if index < COLORS.len() => settings.color = index,
                    "fonte" if index < FONTS.len() => settings.font = index,
                    _ => {}
                }
            }
        }
        settings
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path().ok_or(io::Error::new(
            io::ErrorKind::NotFound,
            "LOCALAPPDATA indisponível",
        ))?;
        let folder = path.parent().expect("pasta Pulso");
        fs::create_dir_all(folder)?;
        fs::write(path, format!("cor={}\nfonte={}\n", self.color, self.font))
    }

    fn path() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("Pulso/aparencia.ini"))
    }
}
