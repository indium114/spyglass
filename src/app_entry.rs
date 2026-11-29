use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn resolve_wayland_icon(app_id: &str) -> Option<PathBuf> {
    let icon_name = find_icon_name(app_id).unwrap_or_else(|| app_id.to_string());

    // try to get direct file paths specified in Icon=
    let icon_path = Path::new(&icon_name);
    if icon_path.is_absolute() && icon_path.exists() {
        return Some(icon_path.to_path_buf());
    }

    // else search standard XDG icon directories
    find_icon_file(&icon_name)
}

/// searches .desktop files for a matching app_id or StartupWMClass and extracts Icon=
fn find_icon_name(app_id: &str) -> Option<String> {
    let lower_id = app_id.to_lowercase();
    let app_dirs = get_xdg_dirs(
        "XDG_DATA_DIRS",
        "/usr/local/share:/usr/share",
        "applications",
    );

    // look for app.desktop
    for dir in &app_dirs {
        for candidate in [format!("{app_id}.desktop"), format!("{lower_id}.desktop")] {
            let path = dir.join(candidate);
            if let Some(icon) = parse_desktop_file(&path, None) {
                return Some(icon);
            }
        }
    }

    // fallback to StartupWMClass (xwayland/electron)
    for dir in &app_dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("desktop")
                && let Some(icon) = parse_desktop_file(&path, Some(app_id))
            {
                return Some(icon);
            }
        }
    }

    None
}

/// parse .ini file to get app icon
fn parse_desktop_file(path: &Path, match_wm_class: Option<&str>) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_main_section = false;
    let mut icon = None;
    let mut wm_class_matched = match_wm_class.is_none();

    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_section || line.starts_with('#') {
            continue;
        }

        if let Some((key, val)) = line.split_once('=') {
            match key.trim() {
                "Icon" => icon = Some(val.trim().to_string()),
                "StartupWMClass"
                    if !wm_class_matched
                        && val.trim().eq_ignore_ascii_case(match_wm_class.unwrap()) =>
                {
                    wm_class_matched = true;
                }
                _ => {}
            }
        }
    }

    if wm_class_matched { icon } else { None }
}

fn find_icon_file(icon_name: &str) -> Option<PathBuf> {
    let mut icon_dirs = get_xdg_dirs("XDG_DATA_DIRS", "/usr/local/share:/usr/share", "icons");
    if let Ok(home) = env::var("HOME") {
        icon_dirs.insert(0, PathBuf::from(home).join(".icons"));
    }

    let extensions = ["svg", "png", "xpm"];
    let preferred_sizes = ["scalable", "256x256", "128x128", "64x64", "48x48"];

    for base_dir in &icon_dirs {
        // use hicolor (xdg fallback theme) as default
        let mut themes = vec![base_dir.join("hicolor")];
        if let Ok(entries) = fs::read_dir(base_dir) {
            // overwrite with installed theme if applicable
            themes.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        }

        for theme in themes {
            for size in &preferred_sizes {
                let apps_dir = theme.join(size).join("apps");
                for ext in &extensions {
                    let candidate = apps_dir.join(format!("{icon_name}.{ext}"));
                    if candidate.exists() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    // legacy fallback
    for ext in &extensions {
        let pixmap = PathBuf::from(format!("/usr/share/pixmaps/{icon_name}.{ext}"));
        if pixmap.exists() {
            return Some(pixmap);
        }
    }

    None
}

fn get_xdg_dirs(env_var: &str, default_sys: &str, subdir: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(data_home) = env::var("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data_home).join(subdir));
    } else if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share").join(subdir));
    }

    let sys_paths = env::var(env_var).unwrap_or_else(|_| default_sys.to_string());
    for p in sys_paths.split(':').filter(|s| !s.is_empty()) {
        dirs.push(PathBuf::from(p).join(subdir));
    }

    // include flatpak exports if not already present in XDG_DATA_DIRS
    let flatpak_sys = PathBuf::from("/var/lib/flatpak/exports/share").join(subdir);
    if !dirs.contains(&flatpak_sys) {
        dirs.push(flatpak_sys);
    }

    dirs
}
