//! K-OMSI Lite's first start. Lite keeps its settings in a folder of its own
//! (`~/.openomsi-lite`): on its first start it takes over the settings, the key bindings and
//! the content folder of the K-OMSI (or openOMSI) installed beside it - which stay as they
//! are there - and makes the settings light, once. What the player chooses afterwards stays.

use super::*;

/// The file in the settings folder that says the settings were made light (deleting it makes
/// them light again at the next start).
const PRESET_STAMP: &str = "komsi-lite-preset";
/// The file that says the settings of a K-OMSI on this computer were looked for.
const ADOPTED_STAMP: &str = "komsi-lite-adopted";

/// What is taken over from `~/.openomsi` (no logs, caches or career).
const TAKEN: &[&str] = &[
    "settings.cfg",
    "launcher.json",
    "radio.cfg",
    "seats.cfg",
    "views.cfg",
    "mirrors.cfg",
    "mirror_hud.cfg",
    "servers.json",
    "favourite-buses.txt",
    "voice_mutes.txt",
    "bans-owner.json",
];

/// First thing at the start of the launcher and of the game, before the settings are read.
pub fn first_start() {
    // (a settings folder the player chose is used as it is)
    let (Some(to), Some(from)) = (
        omsi_cfg::folders::lite_dir().filter(|d| Some(d) == omsi_cfg::folders::user_dir().as_ref()),
        omsi_cfg::folders::komsi_dir(),
    ) else {
        return;
    };
    if to.join(ADOPTED_STAMP).exists() || std::fs::create_dir_all(&to).is_err() {
        return;
    }
    let here = omsi_cfg::folders::program_dir();
    if let Some(content) = here.and_then(|h| content_of_komsi(&from, &h)) {
        let _ = std::fs::write(
            to.join(omsi_cfg::folders::SHARED_CONTENT),
            content.to_string_lossy().as_bytes(),
        );
    }
    take_over(&from, &to);
    let _ = std::fs::write(to.join(ADOPTED_STAMP), "");
}

/// Copy the settings of `from` that `to` does not have, and make `settings.cfg` light.
fn take_over(from: &Path, to: &Path) {
    let missing = |name: &str| !to.join(name).exists() && from.join(name).is_file();
    let light = missing("settings.cfg");
    for name in TAKEN.iter().filter(|n| missing(n)) {
        let _ = std::fs::copy(from.join(name), to.join(name));
    }
    // (the launcher's remembered game is the other edition's)
    let launcher = to.join("launcher.json");
    if let Some(mut v) = std::fs::read_to_string(&launcher)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        if v.get("game").is_some() {
            v["game"] = json!("");
            let _ = std::fs::write(&launcher, v.to_string());
        }
    }
    let inputs = to.join("Inputs");
    if !inputs.exists() && std::fs::create_dir_all(&inputs).is_ok() {
        for f in std::fs::read_dir(from.join("Inputs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.path().is_file())
        {
            let _ = std::fs::copy(f.path(), inputs.join(f.file_name()));
        }
    }
    if light {
        let p = to.join("settings.cfg");
        if let Ok(old) = std::fs::read_to_string(&p) {
            let mut v = settings_from_text(Some(&old));
            lighten(&mut v);
            if whole_file::write_whole(&p, settings_to_text(&v, Some(&old)).as_bytes()).is_ok() {
                mark(to);
            }
        }
    }
}

/// The content folder (mods, maps, buses, plugins) of the newest other openOMSI or K-OMSI on
/// this computer: the one the launcher's settings in `komsi` name, or one in a folder beside
/// `here`.
fn content_of_komsi(komsi: &Path, here: &Path) -> Option<PathBuf> {
    let mut programs: Vec<PathBuf> = std::fs::read_to_string(komsi.join("launcher.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            Some(
                PathBuf::from(v.get("game")?.as_str()?)
                    .parent()?
                    .to_path_buf(),
            )
        })
        .into_iter()
        .collect();
    if let Some(rd) = here.parent().and_then(|p| std::fs::read_dir(p).ok()) {
        programs.extend(rd.flatten().map(|e| e.path()));
    }
    programs
        .into_iter()
        .filter(|d| d != here)
        .filter_map(|d| {
            let made = std::fs::metadata(d.join("openomsi.exe"))
                .ok()?
                .modified()
                .ok()?;
            let named = std::fs::read_to_string(d.join(omsi_cfg::folders::FILE))
                .ok()
                .and_then(|t| omsi_cfg::folders::Folders::parse(&t, &d).content);
            let content = named.unwrap_or_else(|| {
                let own = omsi_cfg::content_folder_of(&d);
                if omsi_cfg::is_writable(&own) {
                    own
                } else {
                    komsi.join("content")
                }
            });
            content
                .join(omsi_cfg::CONTENT_MARKER)
                .exists()
                .then_some((made, content))
        })
        .max_by_key(|(made, _)| *made)
        .map(|(_, content)| content)
}

/// The settings were not made light yet.
pub fn due() -> bool {
    !data_dir().join(PRESET_STAMP).exists()
}

/// The settings are light now.
pub fn done() {
    mark(&data_dir());
}

fn mark(dir: &Path) {
    let _ = std::fs::write(
        dir.join(PRESET_STAMP),
        "K-OMSI Lite made the settings light. Delete this file to have it done again.\n",
    );
}

/// Make the settings `v` light where they ask for more: for a card short of memory (600 m of
/// the map around the camera, small mirrors and shadow maps, no multisampling, SSAO or fog,
/// textures kept compressed) and a busy processor (fewer AI cars, buses and people, the
/// simulation on a thread of its own). What is lighter already stays as it is.
pub fn lighten(v: &mut Value) {
    const AT_MOST: &[(&str, f64)] = &[
        ("msaa", 1.0),
        ("anisotropy", 4.0),
        ("shadow_size", 1024.0),
        ("mirror_size", 128.0),
        ("auto_exposure", 0.0),
        ("pax_density", 0.5),
        ("ai_max_humans", 60.0),
        ("ai_unsched_factor", 60.0),
    ];
    // (the value that means "no limit", and the limit)
    const LIMITS: &[(&str, f64, f64)] = &[("ai_buses", -1.0, 10.0), ("ai_max_parked", 0.0, 40.0)];
    const DISTANCES: &[(&str, f64)] = &[("view_distance", 600.0), ("max_obj_dist", 500.0)];
    const OFF: &[&str] = &[
        "ssao",
        "volumetric_fog",
        "detailed_trees",
        "cloud_shadows",
        "light_glow",
        "ray_tracing",
    ];
    const ON: &[&str] = &[
        "texture_compression",
        "gpu_texture_compression",
        "sim_thread",
    ];
    // (each list from the lightest up, then the one Lite allows)
    const CHOICES: &[(&str, &[&str], usize)] = &[
        ("graphics", &["vanilla", "vanilla_plus", "enhanced"], 1),
        ("mirror_refresh", &["off", "eco", "full", "every"], 1),
        ("mirror_quality", &["standard", "enhanced"], 0),
        ("rain_quality", &["low", "medium", "high"], 0),
        ("puddles", &["off", "low", "high"], 0),
        ("cloud_quality", &["low", "high"], 0),
        ("light_shadows", &["off", "street", "all"], 0),
        ("street_light", &["off", "auto", "on"], 0),
    ];
    let number = |v: &Value, k: &str| {
        v.get(k).and_then(|x| {
            x.as_f64()
                .or_else(|| x.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        })
    };
    // (whole numbers stay whole: the settings file's writer asks for them)
    let whole = |x: f64| {
        if x.fract() == 0.0 {
            json!(x as i64)
        } else {
            json!(x)
        }
    };
    for (k, most) in AT_MOST {
        if number(v, k).is_none_or(|x| x > *most) {
            v[*k] = whole(*most);
        }
    }
    for (k, none, most) in LIMITS {
        if number(v, k).is_none_or(|x| x == *none || x > *most) {
            v[*k] = whole(*most);
        }
    }
    for (k, most) in DISTANCES {
        if number(v, k).is_none_or(|x| x <= 0.0 || x > *most) {
            v[*k] = json!(most.to_string());
        }
    }
    if number(v, "min_obj_size").is_none_or(|x| x < 0.02) {
        v["min_obj_size"] = json!(0.02);
    }
    for k in OFF {
        v[*k] = json!(false);
    }
    for k in ON {
        v[*k] = json!(true);
    }
    for (k, from_light, most) in CHOICES {
        let at = v
            .get(*k)
            .and_then(|x| x.as_str())
            .and_then(|x| from_light.iter().position(|c| *c == x));
        if at.is_none_or(|i| i > *most) {
            v[*k] = json!(from_light[*most]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("komsi-lite-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn heavy_settings_are_made_light_and_lighter_ones_stay() {
        let mut v = settings_from_text(Some(
            "graphics=enhanced\nmsaa=4\nmirror_size=512\nview_distance=2000\nai_max_humans=200\nvolume=0.3\n",
        ));
        lighten(&mut v);
        let text = settings_to_text(&v, None);
        let v = settings_from_text(Some(&text));
        assert_eq!(v["graphics"], json!("vanilla_plus"));
        assert_eq!((&v["msaa"], &v["mirror_size"]), (&json!(1), &json!(128)));
        assert_eq!(v["ai_max_humans"].as_f64(), Some(60.0));
        assert_eq!(v["ai_buses"].as_f64(), Some(10.0));
        assert_eq!(v["sim_thread"], json!(true));
        assert_eq!(v["volume"].as_f64(), Some(0.3));
        assert!(text.lines().any(|l| l == "view_distance=600"), "{text}");

        let mut low = settings_from_text(Some(
            "graphics=vanilla\nview_distance=300\nai_max_humans=20\nai_buses=0\nmirror_refresh=off\n",
        ));
        lighten(&mut low);
        assert_eq!(low["graphics"], json!("vanilla"));
        assert_eq!(low["mirror_refresh"], json!("off"));
        assert_eq!(low["ai_max_humans"].as_f64(), Some(20.0));
        assert_eq!(low["ai_buses"].as_f64(), Some(0.0));
        assert!(
            settings_to_text(&low, None)
                .lines()
                .any(|l| l == "view_distance=300")
        );
    }

    #[test]
    fn the_settings_of_k_omsi_are_taken_over_once_and_left_alone_there() {
        let (from, to) = (folder("from"), folder("to"));
        std::fs::create_dir_all(from.join("Inputs")).unwrap();
        std::fs::write(from.join("Inputs/keyboard.cfg"), "keys").unwrap();
        std::fs::write(from.join("settings.cfg"), "msaa=8\nvolume=0.3\n").unwrap();
        std::fs::write(
            from.join("launcher.json"),
            r#"{"game":"C:/x/openomsi.exe","root":"D:/OMSI 2"}"#,
        )
        .unwrap();
        std::fs::write(from.join("game.log"), "log").unwrap();
        take_over(&from, &to);
        assert_eq!(
            std::fs::read_to_string(from.join("settings.cfg")).unwrap(),
            "msaa=8\nvolume=0.3\n"
        );
        let v = settings_from_text(Some(
            &std::fs::read_to_string(to.join("settings.cfg")).unwrap(),
        ));
        assert_eq!(
            (v["msaa"].as_i64(), v["volume"].as_f64()),
            (Some(1), Some(0.3))
        );
        let l: Value =
            serde_json::from_str(&std::fs::read_to_string(to.join("launcher.json")).unwrap())
                .unwrap();
        assert_eq!((&l["game"], &l["root"]), (&json!(""), &json!("D:/OMSI 2")));
        assert!(to.join("Inputs/keyboard.cfg").exists() && !to.join("game.log").exists());
        assert!(to.join(PRESET_STAMP).exists());
        // (settings the player has in Lite are not written over)
        std::fs::write(to.join("settings.cfg"), "msaa=4\n").unwrap();
        take_over(&from, &to);
        assert_eq!(
            std::fs::read_to_string(to.join("settings.cfg")).unwrap(),
            "msaa=4\n"
        );
        std::fs::remove_dir_all(&from).ok();
        std::fs::remove_dir_all(&to).ok();
    }

    #[test]
    fn the_content_of_the_k_omsi_beside_it_is_used() {
        let (home, games) = (folder("home"), folder("games"));
        let here = games.join("K-OMSI-Lite");
        for d in [&here, &games.join("K-OMSI"), &games.join("something")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(here.join("openomsi.exe"), "").unwrap();
        assert_eq!(content_of_komsi(&home, &here), None);
        std::fs::write(games.join("K-OMSI/openomsi.exe"), "").unwrap();
        assert_eq!(content_of_komsi(&home, &here), None, "no content there");
        std::fs::write(games.join("K-OMSI").join(omsi_cfg::CONTENT_MARKER), "").unwrap();
        assert_eq!(content_of_komsi(&home, &here), Some(games.join("K-OMSI")));
        std::fs::remove_dir_all(&home).ok();
        std::fs::remove_dir_all(&games).ok();
    }
}
