//! Where openOMSI keeps its own files (#3172): the settings folder (`~/.openomsi`: settings,
//! logs, caches, the launcher's choices) and the content folder (mods, saves, screenshots).
//!
//! Both may be set per installation in `openomsi-folders.cfg` beside the program (beside an
//! .app bundle on macOS), so that two copies of openOMSI keep apart:
//!
//! ```text
//! settings = D:\openOMSI-test\settings
//! content = D:\openOMSI-test\content
//! ```
//!
//! A relative path is taken from the program's folder (`settings = settings` makes a portable
//! copy). `OMSI_USER_DIR` and `OMSI_CONTENT` still win over the file. The file is read once,
//! at the first question: a change applies from the next start.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The file's name, beside the program.
pub const FILE: &str = "openomsi-folders.cfg";

/// What `openomsi-folders.cfg` says (each path made absolute).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folders {
    pub settings: Option<PathBuf>,
    pub content: Option<PathBuf>,
}

impl Folders {
    /// The file's text: `key = path` lines; `#` starts a comment, unknown keys are skipped,
    /// an empty path is none.
    pub fn parse(text: &str, base: &Path) -> Self {
        let mut f = Folders::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            if value.is_empty() {
                continue;
            }
            let path = base.join(value);
            match key.trim().to_ascii_lowercase().as_str() {
                "settings" => f.settings = Some(path),
                "content" => f.content = Some(path),
                _ => {}
            }
        }
        f
    }

    /// The file's text for these folders.
    pub fn to_text(&self) -> String {
        let mut out = String::from(
            "# openOMSI's own folders for this installation (written by the launcher's Setup)\n",
        );
        for (key, p) in [("settings", &self.settings), ("content", &self.content)] {
            if let Some(p) = p {
                out.push_str(&format!("{key} = {}\n", p.display()));
            }
        }
        out
    }
}

/// The folder the program is in (beside the bundle when it sits inside a macOS .app).
pub fn program_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let dir = if dir.ends_with("Contents/MacOS") {
        dir.parent()?.parent()?.parent()?
    } else {
        dir
    };
    Some(dir.to_path_buf())
}

/// `openomsi-folders.cfg` beside the program, as it was at the start.
pub fn configured() -> &'static Folders {
    static READ: OnceLock<Folders> = OnceLock::new();
    READ.get_or_init(|| {
        let Some(dir) = program_dir() else {
            return Folders::default();
        };
        match std::fs::read_to_string(dir.join(FILE)) {
            Ok(text) => Folders::parse(&text, &dir),
            Err(_) => Folders::default(),
        }
    })
}

/// Write `openomsi-folders.cfg` beside the program (both empty: the file is removed). It
/// applies from the next start.
pub fn save(f: &Folders) -> std::io::Result<PathBuf> {
    let dir = program_dir().ok_or_else(|| std::io::Error::other("no program folder"))?;
    let path = dir.join(FILE);
    if f.settings.is_none() && f.content.is_none() {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    } else {
        std::fs::write(&path, f.to_text())?;
    }
    Ok(path)
}

/// The settings folder: `OMSI_USER_DIR`, else the one `openomsi-folders.cfg` names, else
/// `~/.openomsi-lite` (`%USERPROFILE%\.openomsi-lite` on Windows).
pub fn user_dir() -> Option<PathBuf> {
    if let Some(d) = crate::flags::OMSI_USER_DIR
        .live_os()
        .filter(|d| !d.is_empty())
    {
        return Some(PathBuf::from(d));
    }
    if let Some(d) = &configured().settings {
        return Some(d.clone());
    }
    lite_dir()
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// K-OMSI Lite's own settings folder, `~/.openomsi-lite`: beside K-OMSI's, so that the light
/// settings of the one never touch the other's.
pub fn lite_dir() -> Option<PathBuf> {
    Some(home()?.join(".openomsi-lite"))
}

/// The settings folder of K-OMSI and openOMSI, `~/.openomsi`.
pub fn komsi_dir() -> Option<PathBuf> {
    Some(home()?.join(".openomsi"))
}

/// Where the outside tools (the OBIS client, TACO) look for `telemetry.json`: `~/.openomsi`,
/// whichever edition runs, unless a settings folder was chosen.
pub fn telemetry_dir() -> Option<PathBuf> {
    match user_dir() {
        d if d == lite_dir() => komsi_dir(),
        d => d,
    }
}

/// The file in K-OMSI Lite's settings folder that names the content folder it shares with the
/// K-OMSI on this computer (written at Lite's first start; deleted, Lite uses its own).
pub const SHARED_CONTENT: &str = "shared-content.txt";

fn shared_content() -> Option<PathBuf> {
    let text = std::fs::read_to_string(user_dir()?.join(SHARED_CONTENT)).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| p.is_absolute() && p.is_dir())
}

/// The content folder chosen for this installation: `OMSI_CONTENT`, else the one
/// `openomsi-folders.cfg` names, else the one shared with K-OMSI ([`SHARED_CONTENT`]). None:
/// the usual one beside the program.
pub fn content_override() -> Option<PathBuf> {
    content_chosen().or_else(shared_content)
}

/// The content folder the player chose: `OMSI_CONTENT` or `openomsi-folders.cfg`.
pub fn content_chosen() -> Option<PathBuf> {
    crate::flags::OMSI_CONTENT
        .live_os()
        .map(PathBuf::from)
        .or_else(|| configured().content.clone())
}

/// What a game started by the launcher is told, so that it uses the launcher's folders even
/// when it is another program somewhere else.
pub fn for_child() -> Vec<(&'static str, PathBuf)> {
    let mut env = Vec::new();
    if let Some(d) = user_dir().filter(|_| configured().settings.is_some()) {
        env.push(("OMSI_USER_DIR", d));
    }
    if let Some(d) = content_chosen().filter(|_| configured().content.is_some()) {
        env.push(("OMSI_CONTENT", d));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_folders_relative_to_the_program() {
        let base = Path::new("/games/openOMSI");
        let f = Folders::parse(
            "# mine\nsettings = settings\nCONTENT = \"/data/content\" # there\nother = x\n",
            base,
        );
        assert_eq!(f.settings, Some(base.join("settings")));
        assert_eq!(f.content, Some(PathBuf::from("/data/content")));
    }

    #[test]
    fn an_empty_path_is_none_and_the_text_reads_back() {
        let base = Path::new("/games/openOMSI");
        assert_eq!(Folders::parse("settings =\n", base), Folders::default());
        let f = Folders {
            settings: Some(PathBuf::from("/a/settings")),
            content: None,
        };
        assert_eq!(Folders::parse(&f.to_text(), base), f);
    }
}
