use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct Recording {
    pub fps: f64,
    pub samples: usize,
}

pub fn recordings(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension() == Some(OsStr::new("csv"))
            && !entry
                .file_name()
                .to_string_lossy()
                .ends_with("_summary.csv")
            && entry.file_type()?.is_file()
        {
            let modified = entry.metadata()?.modified().ok();
            files.push((modified, path));
        }
    }
    files.sort_unstable_by(|left, right| right.cmp(left));
    Ok(files.into_iter().map(|(_, path)| path).collect())
}

impl Recording {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::read(fs::File::open(path)?)
    }

    fn read(input: impl Read) -> io::Result<Self> {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .trim(csv::Trim::All)
            .from_reader(input);
        let mut fps_column = None;
        let mut samples = 0;
        let mut fps = 0.0;
        for row in reader.records() {
            let row = row?;
            if fps_column.is_none() {
                fps_column = row
                    .iter()
                    .position(|field| field.eq_ignore_ascii_case("fps"));
                continue;
            }
            if let Some(value) = fps_column
                .and_then(|column| row.get(column))
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.0)
            {
                samples += 1;
                fps += (value - fps) / samples as f64;
            }
        }
        if samples == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "A gravação não contém amostras de FPS válidas.",
            ));
        }
        Ok(Self { fps, samples })
    }
}

#[cfg(test)]
mod tests {
    use super::Recording;

    #[test]
    fn reads_the_fps_column_after_mangohud_system_metadata() {
        let data = b"os,cpu,gpu\nLinux,CPU,GPU\nframetime,fps,elapsed\n16.6,60,0\n9,120,100\n8,NaN,200\n7,0,300\n6,,400\n";
        let recording = Recording::read(data.as_slice()).unwrap();
        assert_eq!(recording.samples, 2);
        assert_eq!(recording.fps, 90.0);
    }

    #[test]
    fn rejects_summary_and_empty_recordings() {
        for data in ["0.1% Min FPS,Average FPS\n40,55\n", "fps,frametime\n0,0\n"] {
            assert!(Recording::read(data.as_bytes()).is_err());
        }
    }
}
