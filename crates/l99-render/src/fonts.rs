//! Font loading. Stage 1 reads the font files at run time from a folder; embedding them with `include_bytes!`
//! follows once the font licence texts are in the repository (see assets/fonts/README.md).

use fontdue::{Font, FontSettings};
use std::path::{Path, PathBuf};

pub struct Fonts {
    pub ui: Font,
    pub mono: Option<Font>,
    pub ui_path: PathBuf,
    pub mono_path: Option<PathBuf>,
}

fn load_font(path: &Path) -> Result<Font, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    Font::from_bytes(bytes, FontSettings::default()).map_err(|e| format!("{}: {}", path.display(), e))
}

fn find_font(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<PathBuf> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if name.starts_with(&prefix.to_lowercase()) && name.ends_with(".ttf") && !name.contains("italic") {
            names.push(p);
        }
    }
    names.sort();
    names.into_iter().next()
}

impl Fonts {
    /// Load `Inter*.ttf` (UI font) and optionally `JetBrainsMono*.ttf` from `dir`.
    pub fn load_dir(dir: &Path) -> Result<Fonts, String> {
        let ui_path = find_font(dir, "inter").ok_or_else(|| format!("no Inter*.ttf in {}", dir.display()))?;
        let ui = load_font(&ui_path)?;
        let mono_path = find_font(dir, "jetbrainsmono");
        let mono = match &mono_path {
            Some(p) => Some(load_font(p)?),
            None => None,
        };
        Ok(Fonts { ui, mono, ui_path, mono_path })
    }

    /// Build from font bytes already in memory (used by the plugin once fonts are embedded).
    pub fn from_bytes(ui: Vec<u8>, mono: Option<Vec<u8>>) -> Result<Fonts, String> {
        let ui_font = Font::from_bytes(ui, FontSettings::default()).map_err(|e| e.to_string())?;
        let mono_font = match mono {
            Some(b) => Some(Font::from_bytes(b, FontSettings::default()).map_err(|e| e.to_string())?),
            None => None,
        };
        Ok(Fonts { ui: ui_font, mono: mono_font, ui_path: PathBuf::new(), mono_path: None })
    }

    pub fn mono_or_ui(&self) -> &Font {
        match &self.mono {
            Some(f) => f,
            None => &self.ui,
        }
    }
}

/// Find a font folder for tests: `L99_FONT_DIR`, else `<workspace>/assets/fonts`.
pub fn test_font_dir() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("L99_FONT_DIR") {
        let p = PathBuf::from(d);
        if p.is_dir() {
            return Some(p);
        }
    }
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets").join("fonts");
    if p.is_dir() {
        Some(p)
    } else {
        None
    }
}
