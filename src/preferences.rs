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

pub struct Profiles(Option<BTreeMap<String, Profile>>);

impl Profiles {
    const FILE: &str = "perfis.tsv";

    pub fn load() -> Self {
        Self(Self::read_current().ok())
    }

    fn read_current() -> io::Result<BTreeMap<String, Profile>> {
        let file = path(Self::FILE)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA indisponível"))?;
        Self::load_from(&file)
    }

    fn load_from(file: &std::path::Path) -> io::Result<BTreeMap<String, Profile>> {
        match fs::read_to_string(file) {
            Ok(data) => Self::decode(&data),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let legacy = match fs::read_to_string(file.with_file_name("posicoes.tsv")) {
                    Ok(data) => data,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
                    Err(error) => return Err(error),
                };
                Ok(legacy
                    .lines()
                    .filter_map(|line| {
                        let (game, corner) = line.split_once('\t')?;
                        Self::legacy(corner).map(|profile| (game.to_owned(), profile))
                    })
                    .collect())
            }
            Err(error) => Err(error),
        }
    }

    fn legacy(value: &str) -> Option<Profile> {
        let corner = value.parse::<usize>().ok()?;
        (corner < CORNERS.len()).then_some(Profile::LegacyCorner(corner))
    }

    fn decode(data: &str) -> io::Result<BTreeMap<String, Profile>> {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(b'\t')
            .has_headers(false)
            .from_reader(data.as_bytes());
        let mut profiles = BTreeMap::new();
        for record in reader.records() {
            let row = record?;
            let invalid = || {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "perfis.tsv contém um registro inválido",
                )
            };
            let game = row
                .get(0)
                .filter(|game| !game.is_empty())
                .ok_or_else(invalid)?;
            let profile = match row.get(1) {
                Some("position") => row.get(2).and_then(Self::legacy).ok_or_else(invalid)?,
                Some("profile") => Profile::Custom(OverlaySettings {
                    monitor: row.get(2).ok_or_else(invalid)?.to_owned(),
                    appearance: Appearance::parse(row.get(3).ok_or_else(invalid)?),
                }),
                _ => return Err(invalid()),
            };
            if profiles.insert(game.to_owned(), profile).is_some() {
                return Err(invalid());
            }
        }
        Ok(profiles)
    }

    pub fn effective(&mut self, game: Option<&str>, defaults: &OverlaySettings) -> OverlaySettings {
        if game.is_some() && self.0.is_none() {
            self.0 = Self::read_current().ok();
        }
        match game.and_then(|game| self.0.as_ref()?.get(game)) {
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
        self.0
            .as_ref()
            .is_some_and(|profiles| profiles.contains_key(game))
    }

    pub fn set(&mut self, game: &str, profile: Option<&OverlaySettings>) -> io::Result<()> {
        // Read the full file before replacing it. A sharing violation or a
        // malformed record must never turn the database into an empty one.
        let mut updated = Self::read_current()?;
        if let Some(profile) = profile {
            updated.insert(game.to_owned(), Profile::Custom(profile.clone()));
        } else {
            updated.remove(game);
        }
        write(Self::FILE, &Self::encode(&updated)?)?;
        self.0 = Some(updated);
        Ok(())
    }

    fn encode(profiles: &BTreeMap<String, Profile>) -> io::Result<String> {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(b'\t')
            .from_writer(Vec::new());
        for (game, profile) in profiles {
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
    fn unreadable_or_partial_current_profiles_are_not_replaced_by_legacy_data() {
        let root = std::env::temp_dir().join(format!("pulso-profile-test-{}", std::process::id()));
        let current = root.join("perfis.tsv");
        fs::create_dir_all(&current).unwrap();
        fs::write(root.join("posicoes.tsv"), "legacy\t2\n").unwrap();
        let unreadable = Profiles::load_from(&current);
        fs::remove_dir(&current).unwrap();
        let legacy = Profiles::load_from(&current).unwrap();
        fs::write(&current, "valid\tposition\t4\t\npartial\tprofile\n").unwrap();
        let partial = Profiles::load_from(&current);
        fs::remove_dir_all(root).unwrap();
        assert!(unreadable.is_err());
        assert!(legacy.contains_key("legacy"));
        assert!(partial.is_err());
    }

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
        let settings = BTreeMap::from([
            ("legacy".into(), Profile::LegacyCorner(4)),
            ("game".into(), Profile::Custom(custom.clone())),
        ]);
        let mut loaded = Profiles(Some(
            Profiles::decode(&Profiles::encode(&settings).unwrap()).unwrap(),
        ));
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
