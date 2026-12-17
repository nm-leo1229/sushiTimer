use std::{fs, io, path::PathBuf};

pub const MAX_TRANSPARENCY: u8 = 90;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub period: u64,
    pub volume: u8,
    pub transparency: u8,
    pub tenths: bool,
    pub key: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            period: 7080,
            volume: 50,
            transparency: 0,
            tenths: false,
            key: b'F',
        }
    }
}
pub fn key_name(key: u8) -> Option<String> {
    match key {
        b'A'..=b'Z' | b'0'..=b'9' => Some((key as char).to_string()),
        112..=123 => Some(format!("F{}", key - 111)),
        96..=105 => Some(format!("Num {}", key - 96)),
        _ => None,
    }
}
impl Settings {
    fn path() -> io::Result<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
        Ok(PathBuf::from(base).join("sushiTimer").join("settings.ini"))
    }
    fn decode(data: &str) -> Self {
        let mut s = Self::default();
        for line in data.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let Ok(v) = value.parse::<u64>() else {
                continue;
            };
            match name {
                "period_ms" if (1..=99_999_999).contains(&v) => s.period = v,
                "volume" if v <= 100 => s.volume = v as u8,
                "tenths" if v <= 1 => s.tenths = v == 1,
                "transparency" if v <= MAX_TRANSPARENCY as u64 => s.transparency = v as u8,
                "key" if v <= 255 && key_name(v as u8).is_some() => s.key = v as u8,
                _ => {}
            }
        }
        s
    }
    pub fn load() -> Self {
        Self::path()
            .and_then(fs::read_to_string)
            .map(|s| Self::decode(&s))
            .unwrap_or_default()
    }
    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(
            &tmp,
            format!(
                "period_ms={}\nvolume={}\nkey={}\ntransparency={}\ntenths={}\n",
                self.period,
                self.volume,
                self.key,
                self.transparency,
                u8::from(self.tenths)
            ),
        )?;
        fs::rename(tmp, path)
    }
}
#[test]
fn settings_validation() {
    assert!(Settings::decode("tenths=1").tenths);
    assert_eq!(
        Settings::decode("period_ms=0\nvolume=101\nkey=1\ntransparency=100"),
        Settings::default()
    );
    assert_eq!(
        Settings::decode("period_ms=1234\nvolume=0\nkey=116"),
        Settings {
            period: 1234,
            volume: 0,
            transparency: 0,
            tenths: false,
            key: 116
        }
    );
}
