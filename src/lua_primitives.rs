use crate::app_entry::resolve_wayland_icon;
use mlua::{Lua, LuaSerdeExt};
use spyglass::parse_desktop_file;
use std::{env, fs, path::PathBuf, str::FromStr};

pub fn primitives(state: &mut Lua) {
    let spyglass_table = state.create_table().unwrap();

    let toml_parser = state
        .create_function(|lua, input: String| {
            let table = toml::Table::from_str(&input).map_err(mlua::Error::external)?;

            lua.to_value(&table)
        })
        .unwrap();
    let json_parser = state
        .create_function(|lua, input: String| {
            let value: serde_json::Value =
                serde_json::from_str(&input).map_err(mlua::Error::external)?;

            lua.to_value(&value)
        })
        .unwrap();
    let dir_files = state
        .create_function(|lua, dir: String| {
            let entries = fs::read_dir(&dir).map_err(mlua::Error::external).unwrap();

            let mut files = Vec::new();
            for entry in entries {
                let entry = entry.unwrap();
                let path = entry.path();
                let kind = entry.file_type();

                if kind.as_ref().unwrap().is_file()
                    || (kind.unwrap().is_symlink() && fs::metadata(&path).unwrap().is_file())
                {
                    files.push(path);
                }
            }

            lua.create_sequence_from(files)
        })
        .unwrap();
    let icon_lookup = state
        .create_function(|lua, input: String| {
            let icon = resolve_wayland_icon(&input);
            lua.to_value(&icon)
        })
        .unwrap();
    let desktop_apps = state
        .create_function(|lua, ()| {
            let mut dirs = vec![
                PathBuf::from("/usr/share/applications"),
                PathBuf::from("/usr/local/share/applications"),
                PathBuf::from("/var/lib/flatpak/exports/share/applications"),
                PathBuf::from("/var/lib/snapd/desktop/applications"),
                PathBuf::from("/run/current-system/sw/share/applications"),
            ];

            // Add the user's local applications directory (~/.local/share/applications)
            if let Ok(home) = env::var("HOME") {
                dirs.push(PathBuf::from(&home).join(".local/share/applications"));
                dirs.push(
                    PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"),
                );
            }

            let mut apps = Vec::new();

            for dir in dirs {
                if let Ok(entries) = fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|s| s.to_str()) == Some("desktop")
                            && let Some(app) = parse_desktop_file(&path)
                        {
                            apps.push(app);
                        }
                    }
                }
            }
            lua.create_sequence_from(apps)
        })
        .unwrap();

    let open_popup = state
        .create_function(|lua, id: String| {
            lua.globals().set("_open_popup", id)?;
            Ok(())
        })
        .unwrap();

    spyglass_table.set("toml", toml_parser).unwrap();
    spyglass_table.set("json", json_parser).unwrap();
    spyglass_table.set("files", dir_files).unwrap();
    // TODO: document new primitives
    spyglass_table.set("icon_lookup", icon_lookup).unwrap();
    spyglass_table.set("desktop_apps", desktop_apps).unwrap();
    spyglass_table.set("open_popup", open_popup).unwrap();

    state.globals().set("spyglass", spyglass_table).unwrap();
}
