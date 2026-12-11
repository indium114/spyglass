use mlua::{Lua, LuaSerdeExt, Value};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
};
use ratatui_image::picker::Picker;
use ratatui_textarea::TextArea;
use rayon::prelude::*;
use serde::Deserialize;
use spyglass::{Entry, Lens};
use std::{
    fs,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    str::FromStr,
    thread,
    time::{Duration, Instant},
};

use crate::image_loader::ImageLoader;

mod app_entry;
mod image_loader;
mod lua_primitives;

fn home() -> String {
    let dir = dirs::home_dir();
    dir.map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

struct App {
    state: ListState,
    running: bool,
    query: String,
    results: Vec<Result>,
    image_loader: ImageLoader,
    popup: bool,
    config: Config,
    should_refresh: bool,
    pending_search: bool,
    last_input_at: Instant,
    debounce: Duration,
    mode: Mode,
}

struct Result {
    lens_name: String,
    entry: Entry,
}

#[derive(Clone, Deserialize)]
struct Config {
    pub search_icon_colour_normal: String,
    pub search_box_border_colour_normal: String,
    pub search_icon_colour_insert: String,
    pub search_box_border_colour_insert: String,
    pub list_border_colour: String,
    pub list_highlight_colour: String,
    pub list_description_deselected_colour: String,
    pub lens_colour: String,
    pub image_workers: Option<usize>,
    pub search_debounce_ms: Option<u64>,
}

#[derive(PartialEq)]
enum Mode {
    Insert,
    Normal,
}

impl App {
    pub fn new() -> Self {
        // MARK: load config
        let config_path = home() + "/.config/spyglass/globalconfig.toml";
        let contents = fs::read_to_string(config_path)
            .expect("~/.config/spyglass/globalconfig.toml does not exist");
        let config: Config = toml::from_str(&contents)
            .expect("~/.config/spyglass/globalconfig.toml is not valid toml");

        // decide image protocol based on terminal capabilities
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        let mut list_state = ListState::default();
        list_state.select(Some(0));
        Self {
            state: list_state,
            running: true,
            query: "".to_string(),
            // TODO: should `workers` be configurable?
            image_loader: ImageLoader::new(picker, config.image_workers.unwrap_or(8)),
            results: Vec::new(),
            popup: false,
            config: config.clone(),
            should_refresh: true,
            pending_search: false,
            last_input_at: Instant::now(),
            debounce: Duration::from_millis(config.search_debounce_ms.unwrap_or(150)),
            mode: Mode::Insert,
        }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let mut lua = Lua::new();
        lua_primitives::primitives(&mut lua);

        // MARK: lenses
        let path = home() + "/.config/spyglass/lenses/";
        let lenses: Vec<Lens> = spyglass::load_lenses(&lua, &path);

        if self.state.selected().is_none() {
            self.state.select(Some(0));
        }

        thread::sleep(Duration::from_millis(80));
        while ratatui::crossterm::terminal::size()
            .map(|(w, h)| w == 0 || h == 0)
            .unwrap_or(true)
        {
            thread::sleep(Duration::from_millis(10));
        }

        let mut textarea = TextArea::default();
        let mut needs_redraw = true;
        while self.running {
            if self.pending_search && self.last_input_at.elapsed() >= self.debounce {
                self.pending_search = false;
                self.should_refresh = true;
                needs_redraw = true;
            }

            if self.image_loader.poll() {
                needs_redraw = true;
            }

            if needs_redraw {
                terminal.draw(|frame| {
                    self.render(frame, &mut textarea, &lenses, &lua);
                })?;
                needs_redraw = false;
            }

            if self.keybinds(&mut textarea)? {
                needs_redraw = true;
            }
        }

        Ok(())
    }

    fn render(
        &mut self,
        frame: &mut Frame,
        textarea: &mut TextArea,
        lenses: &Vec<Lens>,
        lua: &Lua,
    ) {
        // MARK: searching
        if self.should_refresh {
            self.results = Vec::new();
            if self.query.contains('#') {
                let split = self.query.split('#').collect::<Vec<&str>>();
                let lens_filter: String = split[0].to_string();
                let query = split[1].trim().to_string();

                for lens in lenses {
                    if (lens.name == lens_filter) || (lens.short_name == lens_filter) {
                        let sent_query = match lens.case_sensitive {
                          true => query.clone(),
                          false => query.clone().to_lowercase(),
                        };
                        let value: Value = lens.search.call(sent_query.clone()).unwrap();
                        let entries: Vec<Entry> = lua.from_value(value).unwrap();
                        for entry in entries {
                            self.results.push(Result {
                                lens_name: lens.name.clone(),
                                entry,
                            });
                        }
                    }
                }
            } else if self.query.contains('@') {
                let split = self.query.split('@').collect::<Vec<&str>>();
                let lens_filter: String = split[1].to_string();
                let query = split[0].trim().to_string();

                for lens in lenses {
                    if (lens.name == lens_filter) || (lens.short_name == lens_filter) {
                        let sent_query = match lens.case_sensitive {
                          true => query.clone(),
                          false => query.clone().to_lowercase(),
                        };
                        let value: Value = lens.search.call(sent_query.clone()).unwrap();
                        let entries: Vec<Entry> = lua.from_value(value).unwrap();
                        for entry in entries {
                            self.results.push(Result {
                                lens_name: lens.name.clone(),
                                entry,
                            });
                        }
                    }
                }
            } else {
                for lens in lenses {
                    if lens.explicit_call {
                        continue;
                    }
                    let sent_query = match lens.case_sensitive {
                      true => &self.query,
                      false => &self.query.to_lowercase(),
                    };
                    let value: Value = lens.search.call(sent_query.clone()).unwrap();
                    let entries: Vec<Entry> = lua.from_value(value).unwrap();

                    for entry in entries {
                        self.results.push(Result {
                            lens_name: lens.name.clone(),
                            entry,
                        });
                    }
                }
            }
            self.should_refresh = false;
        }

        if self.state.selected().is_none() {
            self.state.select(Some(0));
        }

        // MARK: rendering
        let master_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints(vec![Constraint::Length(3), Constraint::Fill(1)])
            .split(frame.area());
        let topbar_layout = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(vec![Constraint::Length(6), Constraint::Fill(1)])
            .split(master_layout[0]);

        let search_icon = match self.mode {
            Mode::Normal => "   ",
            Mode::Insert => "   ",
        };
        let icon_style = match self.mode {
            Mode::Normal => Style::default()
                .fg(Color::from_str(&self.config.search_icon_colour_normal).unwrap()),
            Mode::Insert => Style::default()
                .fg(Color::from_str(&self.config.search_icon_colour_insert).unwrap()),
        };

        frame.render_widget(
            Paragraph::new(search_icon).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(icon_style)
                    .border_type(BorderType::Rounded),
            ),
            topbar_layout[0],
        );

        // MARK: textarea
        let textarea_style = match self.mode {
            Mode::Normal => Style::new()
                .fg(Color::from_str(&self.config.search_box_border_colour_normal).unwrap()),
            Mode::Insert => Style::new()
                .fg(Color::from_str(&self.config.search_box_border_colour_insert).unwrap()),
        };
        textarea.set_block(
            Block::new()
                .title_bottom(
                    Line::from(
                        "<".to_string()
                            + &(self.state.selected().unwrap_or(0) + 1).to_string()
                            + "/"
                            + &self.results.len().to_string()
                            + ">",
                    )
                    .right_aligned(),
                )
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(textarea_style),
        );
        textarea.set_placeholder_text("Search...");
        self.query = textarea
            .lines()
            .join(" ")
            .trim_end()
            .to_string();

        frame.render_widget(&*textarea, topbar_layout[1]);

        // MARK: list
        let list = List::new(
            self.results
                .par_iter()
                .map(|n| {
                    let icon_span = if n.entry.image.is_some() {
                        Span::raw(" ")
                    } else {
                        Span::raw(n.entry.icon.clone())
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            n.lens_name.clone() + "#",
                            Style::default().fg(Color::from_str(&self.config.lens_colour).unwrap()),
                        ),
                        Span::raw(" "),
                        icon_span,
                        Span::raw(" "),
                        Span::raw(n.entry.title.clone()),
                        Span::raw(" "),
                        Span::styled(
                            " | ".to_string() + &n.entry.description.clone(),
                            Style::default().fg(Color::from_str(
                                &self.config.list_description_deselected_colour,
                            )
                            .unwrap()),
                        ),
                    ]))
                })
                .collect::<Vec<ListItem>>(),
        )
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(
                    Style::new().fg(Color::from_str(&self.config.list_border_colour).unwrap()),
                )
                .border_type(BorderType::Rounded),
        )
        .highlight_symbol("▌")
        .highlight_style(
            Style::new().fg(Color::from_str(&self.config.list_highlight_colour).unwrap()),
        );
        frame.render_stateful_widget(list, master_layout[1], &mut self.state);

        // receive all loaded images from loading thread
        // replace all image-containing entries' icon placeholders with images
        for (row, n) in self
            .results
            .iter_mut()
            .skip(self.state.offset())
            .take((master_layout[1].height - 2) as usize)
            .enumerate()
        {
            if let Some(image_path) = &n.entry.image
                && let Some(protocol) = self.image_loader.get_or_queue(image_path)
            {
                let x = master_layout[1].x + n.lens_name.chars().count() as u16 + 4;
                let y = master_layout[1].y + 1 + row as u16;
                frame.render_widget(ratatui_image::Image::new(protocol), Rect::new(x, y, 2, 1));
            }
        }

        // MARK: context menu popup
        // get id of currently viewed context menu
        let context_menu_id = lua
            .globals()
            .get::<Option<String>>("_open_popup")
            .unwrap_or(None);
        if let Some(context_id) = context_menu_id
            && let Some(abs_row) = self.results.iter().position(|n| n.entry.id == context_id)
            && let Some(visible_row) = abs_row.checked_sub(self.state.offset())
        {
            let area = frame.area();
            let list_area = master_layout[1];
            let visible_height = list_area.height.saturating_sub(2) as usize;
            if visible_row < visible_height {
                let raw_y = list_area.y + 1 + visible_row as u16;
                let raw_x = list_area.x + 5;

                let popup_width = 20.min(area.width);
                let popup_height = 10.min(area.height);

                let y = raw_y.min(area.height.saturating_sub(popup_height));
                let x = raw_x.min(area.width.saturating_sub(popup_width));
                let popup_area = Rect::new(x, y, popup_width, popup_height);

                frame.render_widget(Clear, popup_area);

                let popup = Paragraph::new("Popup content")
                    .block(Block::default().title("Popup").borders(Borders::ALL));
                frame.render_widget(popup, popup_area);
            }
        }

        // MARK: lens list popup
        struct LensListEntry {
            name: String,
            short_name: String,
            builtin_chip: String,
            explicit_call_chip: String,
            case_sensitive_chip: String,
        }

        if self.popup {
            let lens_names: Vec<LensListEntry> = lenses
                .iter()
                .map(|l| LensListEntry {
                    name: l.name.clone(),
                    short_name: l.short_name.clone(),
                    builtin_chip: match l.custom {
                        true => "".to_string(),
                        false => " [b]".to_string(), // applies if _not_ custom, in contrast to other attribute chips
                    },
                    explicit_call_chip: match l.explicit_call {
                        true => " [e]".to_string(),
                        false => "".to_string(),
                    },
                    case_sensitive_chip: match l.case_sensitive {
                        true => " [c]".to_string(),
                        false => "".to_string(),
                    },
                })
                .collect();
            let lens_lines: Vec<Line> = lens_names
                .par_iter()
                .map(|n| {
                    Line::from(vec![
                        Span::styled(n.name.to_owned() + "#", Style::default().fg(Color::Yellow)),
                        Span::styled(
                            " (aliased to: ".to_string() + &n.short_name + "#)",
                            Style::default().fg(Color::Gray),
                        ),
                        Span::styled(n.builtin_chip.clone(), Style::default().fg(Color::Cyan)),
                        Span::styled(
                            n.explicit_call_chip.clone(),
                            Style::default().fg(Color::Red),
                        ),
                        Span::styled(
                            n.case_sensitive_chip.clone(),
                            Style::default().fg(Color::Magenta),
                        )
                    ])
                })
                .collect();

            let popup_area = frame
                .area()
                .centered(Constraint::Percentage(50), Constraint::Percentage(70));
            frame.render_widget(Clear, popup_area);
            frame.render_widget(
                Paragraph::new(Text::from(lens_lines)).block(
                    Block::default()
                        .title_top(Line::from(" Available lenses ").left_aligned())
                        .title_top(
                            Line::from(" v".to_string() + env!("CARGO_PKG_VERSION") + " ")
                                .right_aligned(),
                        )
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::from_str("#cba6f7").unwrap()))
                        .border_type(BorderType::Rounded),
                ),
                popup_area,
            );
        }
    }

    fn keybinds(&mut self, textarea: &mut TextArea) -> std::io::Result<bool> {
        if !event::poll(Duration::from_millis(16))? {
            return Ok(false);
        }
        match event::read()? {
            Event::Key(key_event) if key_event.kind == KeyEventKind::Press => {
                match (key_event.modifiers, key_event.code) {
                    (KeyModifiers::NONE, KeyCode::Esc)
                        if !self.popup && self.mode == Mode::Normal =>
                    {
                        self.running = false
                    }
                    (KeyModifiers::NONE, KeyCode::Esc)
                        if self.mode == Mode::Insert && !self.popup =>
                    {
                        self.mode = Mode::Normal
                    }
                    (KeyModifiers::NONE, KeyCode::Char('i'))
                    | (KeyModifiers::NONE, KeyCode::Char(';'))
                        if self.mode == Mode::Normal =>
                    {
                        self.mode = Mode::Insert
                    }
                    (KeyModifiers::NONE, KeyCode::Up)
                    | (KeyModifiers::CONTROL, KeyCode::Char('k')) => self.state.select_previous(),
                    (KeyModifiers::NONE, KeyCode::Down)
                    | (KeyModifiers::CONTROL, KeyCode::Char('j')) => self.state.select_next(),
                    (KeyModifiers::NONE, KeyCode::Char('k')) if self.mode == Mode::Normal => {
                        self.state.select_previous()
                    }
                    (KeyModifiers::NONE, KeyCode::Char('j')) if self.mode == Mode::Normal => {
                        self.state.select_next()
                    }
                    (KeyModifiers::NONE, KeyCode::Enter) => {
                        if let Some(i) = self.state.selected()
                            && let Some(result) = self.results.get(i)
                        {
                            let mut cmd = Command::new("sh");
                            cmd.arg("-c")
                                .arg(result.entry.enter.clone())
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .process_group(0);
                            let _ = cmd.spawn();
                            self.running = false;
                        }
                    }
                    (KeyModifiers::NONE, KeyCode::Tab) => {
                        if let Some(i) = self.state.selected()
                            && let Some(result) = self.results.get(i)
                            && let Some(alternate) = &(result.entry.alternate)
                        {
                            let mut cmd = Command::new("sh");
                            cmd.arg("-c")
                                .arg(alternate)
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .process_group(0);
                            let _ = cmd.spawn();
                            self.running = false;
                        }
                    }
                    (KeyModifiers::NONE, KeyCode::Char('?')) => self.popup = true,
                    (KeyModifiers::NONE, KeyCode::Esc) if self.popup => self.popup = false,
                    _ if self.mode == Mode::Insert => {
                        let previous = self.query.clone();
                        textarea.input(key_event);
                        self.query = textarea.lines().join(" ").trim_end().to_lowercase();

                        if self.query != previous {
                            self.state.select(Some(0));
                            self.pending_search = true;
                            self.last_input_at = Instant::now();
                        }
                    }
                    _ => (),
                }
            }
            _ => (),
        }

        Ok(true)
    }
}

fn main() -> std::io::Result<()> {
    let _ = color_eyre::install();
    ratatui::run(|terminal| App::new().run(terminal))
}
