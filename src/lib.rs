use image::{DynamicImage, ImageReader, RgbaImage};
use mlua::{Function, IntoLua, Lua, Table, Value};
use ratatui::layout::Size;
use ratatui_image::{Resize, picker::Picker, protocol::Protocol};
use resvg::{tiny_skia, usvg};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

mod builtins;

pub struct Lens {
    pub name: String,
    pub short_name: String,
    pub explicit_call: bool,
    pub custom: bool,
    pub search: Function,
}

#[derive(Clone, Deserialize)]
pub struct Entry {
    /// unique internal id for each entry
    pub id: String,
    /// user-facing, 'pretty' title
    pub title: String,
    /// entry description
    pub description: String,
    /// single-character icon for the entry
    pub icon: String,
    /// extra info, typically used if `enter()` needs more info
    pub meta: String,
    /// function to run when the user presses _Enter_ on the entry
    pub enter: String,
    /// alternate function to run when the user presses _Tab_ on the entry
    pub alternate: Option<String>,
    /// path to image
    pub image: Option<String>,
}

impl IntoLua for Entry {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.set("id", self.id)?;
        table.set("title", self.title)?;
        table.set("description", self.description)?;
        table.set("icon", self.icon)?;
        table.set("meta", self.meta)?;
        table.set("enter", self.enter)?;
        table.set("alternate", self.alternate)?;
        table.set("image", self.image)?;
        Ok(Value::Table(table))
    }
}

pub fn load_lenses(lua: &Lua, dir: &str) -> Vec<Lens> {
    let mut lenses: Vec<Lens> = Vec::new();
    lenses.extend(builtins::init(lua));

    if std::path::Path::new(dir).is_dir() {
        for item in fs::read_dir(dir).unwrap_or_else(|_| panic!("{dir} does not exist")) {
            let path = item.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }

            let src = fs::read_to_string(&path).unwrap();
            let table: Table = lua
                .load(&src)
                .set_name(path.to_string_lossy())
                .eval()
                .unwrap();

            lenses.push(Lens {
                name: table.get("name").unwrap(),
                short_name: table.get("shortName").unwrap(),
                explicit_call: table.get("explicitCall").unwrap(),
                custom: true,
                search: table.get("search").unwrap(),
            })
        }
    }

    lenses
}

pub fn load_image_protocol(path: &Path, picker: &Picker) -> Option<Protocol> {
    let dyn_img = decode_image(path)?;
    match picker.new_protocol(dyn_img, Size::new(2, 1), Resize::Fit(None)) {
        Ok(proto) => Some(proto),
        Err(e) => {
            eprintln!("Failed to create protocol: {:?}", e);
            None
        }
    }
}

fn decode_image(path: &Path) -> Option<DynamicImage> {
    if path.extension().and_then(|e| e.to_str()) == Some("svg") {
        let svg_data = fs::read(path).ok()?;
        let tree = usvg::Tree::from_data(&svg_data, &usvg::Options::default()).ok()?;
        let size = tree.size().to_int_size();

        // render SVG at 64x64 (or native size)
        let (width, height) = (64, 64);
        let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
        let scale_x = width as f32 / size.width() as f32;
        let scale_y = height as f32 / size.height() as f32;
        let transform = tiny_skia::Transform::from_scale(scale_x, scale_y);

        resvg::render(&tree, transform, &mut pixmap.as_mut());

        let rgba = RgbaImage::from_raw(width, height, pixmap.take())?;
        Some(DynamicImage::ImageRgba8(rgba))
    } else {
        ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()
    }
}

#[derive(Clone, Deserialize)]
pub struct App {
    name: Option<String>,
    exec: Option<String>,
    icon: Option<String>,
    path: PathBuf,
    context_menu: Vec<ContextMenuEntry>,
}

impl IntoLua for App {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        let table = lua.create_table()?;
        table.set("name", self.name)?;
        table.set("exec", self.exec)?;
        table.set("icon", self.icon)?;
        table.set("path", self.path)?;
        table.set("context", self.context_menu)?;
        Ok(Value::Table(table))
    }
}

#[derive(Clone, Default, Deserialize)]
pub struct ContextMenuEntry {
    id: String,
    name: Option<String>,
    exec: Option<String>,
}

impl IntoLua for ContextMenuEntry {
    fn into_lua(self, lua: &Lua) -> mlua::prelude::LuaResult<Value> {
        let table = lua.create_table()?;
        table.set("id", self.id)?;
        table.set("name", self.name)?;
        table.set("exec", self.exec)?;
        Ok(Value::Table(table))
    }
}

pub enum Section {
    None,
    DesktopEntry,
    DesktopAction,
}
pub fn parse_desktop_file(path: &Path) -> Option<App> {
    let content = fs::read_to_string(path).ok()?;
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut context_menu = Vec::new();
    let mut current_section = Section::None;

    for line in content.lines() {
        let line = line.trim();

        if line.starts_with('[') && line.ends_with(']') {
            if line == "[Desktop Entry]" {
                current_section = Section::DesktopEntry;
            } else if let Some(action_id) = line
                .strip_prefix("[Desktop Action ")
                .and_then(|s| s.strip_suffix(']'))
            {
                current_section = Section::DesktopAction;
                context_menu.push(ContextMenuEntry {
                    id: action_id.to_string(),
                    ..Default::default()
                });
            } else {
                current_section = Section::None;
            }
            continue;
        }

        match current_section {
            Section::DesktopEntry => {
                if line == "NoDisplay=true" || line == "Hidden=true" {
                    return None;
                }
                if let Some(val) = line.strip_prefix("Name=") {
                    if name.is_none() {
                        name = Some(val.to_string());
                    }
                } else if let Some(val) = line.strip_prefix("Exec=") {
                    if exec.is_none() {
                        exec = Some(val.to_string());
                    }
                } else if let Some(val) = line.strip_prefix("Icon=")
                    && icon.is_none()
                {
                    icon = Some(val.to_string());
                }
            }
            Section::DesktopAction => {
                if let Some(action) = context_menu.last_mut() {
                    if let Some(val) = line.strip_prefix("Name=") {
                        if action.name.is_none() {
                            action.name = Some(val.to_string());
                        }
                    } else if let Some(val) = line.strip_prefix("Exec=")
                        && action.exec.is_none()
                    {
                        action.exec = Some(val.to_string());
                    }
                    // in case we want icons in context menu entries in future
                    //else if let Some(val) = line.strip_prefix("Icon=") {
                    // if action.icon.is_none() {
                    //     action.icon = Some(val.to_string());
                    // }
                    // }
                }
            }
            Section::None => {}
        }
    }

    Some(App {
        name,
        exec,
        icon,
        context_menu,
        path: path.to_path_buf(),
    })
}
