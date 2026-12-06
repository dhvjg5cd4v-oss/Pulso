use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

pub const CORNERS: [&str; 6] = [
    "Superior direito",
    "Superior esquerdo",
    "Inferior direito",
    "Inferior esquerdo",
    "Superior central",
    "Inferior central",
];

pub fn path(file: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("Pulso").join(file))
}

pub fn read(file: &str) -> String {
    path(file)
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_default()
}

pub fn write(file: &str, content: &str) -> io::Result<()> {
    let path = path(file).ok_or(io::Error::new(
        io::ErrorKind::NotFound,
        "LOCALAPPDATA indisponível",
    ))?;
    fs::create_dir_all(path.parent().expect("pasta Pulso"))?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&temporary, content).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub struct Profiles(BTreeMap<String, usize>);

impl Profiles {
    pub fn load() -> Self {
        Self(
            read("posicoes.tsv")
                .lines()
                .filter_map(|line| {
                    let (game, position) = line.split_once('\t')?;
                    let position = position.parse::<usize>().ok()?;
                    (position < CORNERS.len()).then(|| (game.to_owned(), position))
                })
                .collect(),
        )
    }

    pub fn corner(&self, game: Option<&str>, fallback: usize) -> usize {
        game.and_then(|game| self.0.get(game).copied())
            .unwrap_or(fallback)
    }

    pub fn set_corner(&mut self, game: &str, corner: usize) -> io::Result<()> {
        self.0.insert(game.to_owned(), corner);
        let data: String = self
            .0
            .iter()
            .map(|(game, corner)| format!("{game}\t{corner}\n"))
            .collect();
        write("posicoes.tsv", &data)
    }
}
