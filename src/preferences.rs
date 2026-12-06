use crate::appearance::Appearance;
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

#[derive(Clone)]
pub struct OverlaySettings {
    pub appearance: Appearance,
    pub monitor: String,
}

impl OverlaySettings {
    pub fn load() -> Self {
        let text = read("aparencia.ini");
        let monitor = text
            .lines()
            .find_map(|line| line.strip_prefix("monitor="))
            .map_or_else(|| read("monitor.txt").trim().to_owned(), str::to_owned);
        Self {
            appearance: Appearance::parse(&text),
            monitor,
        }
    }

    pub fn save(&self) -> io::Result<()> {
        write(
            "aparencia.ini",
            &format!("{}monitor={}\n", self.appearance.encode(), self.monitor),
        )
    }
}

#[derive(Clone)]
enum Profile {
    LegacyCorner(usize),
    Custom(OverlaySettings),
}

#[derive(Clone)]
pub struct Profiles(BTreeMap<String, Profile>);

impl Profiles {
    const FILE: &str = "perfis.tsv";

    pub fn load() -> Self {
        if let Some(data) = path(Self::FILE).and_then(|file| fs::read_to_string(file).ok()) {
            return Self::decode(&data);
        }
        Self(
            read("posicoes.tsv")
                .lines()
                .filter_map(|line| {
                    let (game, corner) = line.split_once('\t')?;
                    Self::legacy(corner).map(|profile| (game.to_owned(), profile))
                })
                .collect(),
        )
    }

    fn legacy(value: &str) -> Option<Profile> {
        let corner = value.parse::<usize>().ok()?;
        (corner < CORNERS.len()).then_some(Profile::LegacyCorner(corner))
    }

    fn decode(data: &str) -> Self {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(b'\t')
            .has_headers(false)
            .from_reader(data.as_bytes());
        Self(
            reader
                .records()
                .filter_map(|line| {
                    let row = line.ok()?;
                    let game = row.get(0)?.to_owned();
                    let profile = match row.get(1)? {
                        "position" => Self::legacy(row.get(2)?)?,
                        "profile" => Profile::Custom(OverlaySettings {
                            monitor: row.get(2)?.to_owned(),
                            appearance: Appearance::parse(row.get(3)?),
                        }),
                        _ => return None,
                    };
                    Some((game, profile))
                })
                .collect(),
        )
    }

    pub fn effective(&self, game: Option<&str>, defaults: &OverlaySettings) -> OverlaySettings {
        match game.and_then(|game| self.0.get(game)) {
            Some(Profile::Custom(profile)) => profile.clone(),
            Some(Profile::LegacyCorner(corner)) => {
                let mut profile = defaults.clone();
                profile.appearance.corner = *corner;
                profile
            }
            None => defaults.clone(),
        }
    }

    pub fn contains(&self, game: &str) -> bool {
        self.0.contains_key(game)
    }

    pub fn set(&mut self, game: &str, profile: Option<&OverlaySettings>) -> io::Result<()> {
        let mut updated = self.clone();
        if let Some(profile) = profile {
            updated
                .0
                .insert(game.to_owned(), Profile::Custom(profile.clone()));
        } else {
            updated.0.remove(game);
        }
        write(Self::FILE, &updated.encode()?)?;
        *self = updated;
        Ok(())
    }

    fn encode(&self) -> io::Result<String> {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(b'\t')
            .from_writer(Vec::new());
        for (game, profile) in &self.0 {
            match profile {
                Profile::LegacyCorner(corner) => {
                    writer.write_record([game.as_str(), "position", &corner.to_string(), ""])?
                }
                Profile::Custom(settings) => writer.write_record([
                    game.as_str(),
                    "profile",
                    &settings.monitor,
                    &settings.appearance.encode(),
                ])?,
            }
        }
        let data = writer.into_inner().map_err(|error| error.into_error())?;
        String::from_utf8(data).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_preserves_monitor_layout_and_migrated_position() {
        let mut defaults = OverlaySettings {
            appearance: Appearance::default(),
            monitor: String::new(),
        };
        defaults.appearance.theme = 2;
        let mut custom = defaults.clone();
        custom.monitor = r"\.\DISPLAY2".into();
        custom.appearance.layout = 2;
        custom
            .appearance
            .metrics
            .toggle(crate::metrics::Metric::GpuTemperature);
        let settings = Profiles(BTreeMap::from([
            ("legacy".into(), Profile::LegacyCorner(4)),
            ("game".into(), Profile::Custom(custom.clone())),
        ]));
        let loaded = Profiles::decode(&settings.encode().unwrap());
        let game = loaded.effective(Some("game"), &defaults);
        assert_eq!(game.monitor, custom.monitor);
        assert_eq!(game.appearance, custom.appearance);
        let legacy = loaded.effective(Some("legacy"), &defaults);
        assert_eq!(legacy.appearance.corner, 4);
        assert_eq!(legacy.appearance.theme, 2);
        assert_eq!(
            loaded.effective(None, &defaults).appearance,
            defaults.appearance
        );
    }
}
