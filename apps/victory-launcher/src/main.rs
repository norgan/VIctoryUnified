//! VIctoryUnified GUI for game settings and tools.

#![windows_subsystem = "windows"]

mod config;
mod game_options;
mod launch;
mod payload;
mod saves;
mod settings;
mod vars;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Color32, RichText};

use launch::Event;
use settings::{FrameGen, Preset, Settings, Upscaler};

const ACCENT: Color32 = Color32::from_rgb(0x3d, 0xd6, 0x8c);
const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x29);
const DIM: Color32 = Color32::from_gray(150);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    GameOptions,
    Tools,
}

struct App {
    root: PathBuf,
    settings: Settings,
    saved: Settings,
    page: Page,
    log: Vec<String>,
    events: Receiver<Event>,
    send: Sender<Event>,
    game_running: bool,
    tool_running: bool,
    smooth_motion_available: bool,
    options: game_options::State,
}

impl App {
    fn new(root: PathBuf) -> App {
        let settings = initial_settings(&root);
        let (send, events) = channel();
        let mut log = Vec::new();
        let smooth_motion_available = match payload::install(&root) {
            Ok(()) => launch::smooth_motion_available(&root),
            Err(error) => {
                log.push(format!("The runtime could not be installed: {error}"));
                false
            }
        };
        // `--page play|graphics|performance|tools`: the page it opens on.
        let mut args = std::env::args().skip(1);
        let mut page = Page::Play;
        let mut play_now = false;
        while let Some(arg) = args.next() {
            if arg == "--play" {
                play_now = true;
            } else if arg == "--page" {
                page = match args.next().as_deref() {
                    Some("options" | "graphics" | "performance") => Page::GameOptions,
                    Some("tools") => Page::Tools,
                    _ => Page::Play,
                };
            }
        }
        let mut app = App {
            root,
            saved: settings.clone(),
            settings,
            page,
            log,
            events,
            send,
            game_running: false,
            tool_running: false,
            smooth_motion_available,
            options: game_options::State::default(),
        };
        // `--play`: start with the saved settings at once (a desktop shortcut).
        if play_now {
            if launch::is_game_dir(&app.settings.game_dir) {
                app.start_game();
            } else {
                app.log.push("--play: pick the game folder first.".into());
            }
        }
        app
    }

    fn start_game(&mut self) {
        self.log.push(format!(
            "Play: preset {}, {}",
            self.settings.preset().name(),
            summary(&self.settings)
        ));
        launch::play(self.root.clone(), self.settings.clone(), self.send.clone());
        self.game_running = true;
    }

    fn poll(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Line(line) => self.log.push(line),
                Event::GameEnded(code) => {
                    self.game_running = false;
                    self.log.push(match code {
                        Some(0) => "The game has ended.".into(),
                        None => "The game closed without an exit code.".into(),
                        Some(c) => format!("The game ended with code {c}."),
                    });
                }
                Event::ToolDone => self.tool_running = false,
            }
        }
        if self.log.len() > 400 {
            self.log.drain(..self.log.len() - 400);
        }
        if self.settings != self.saved {
            if let Err(e) = self.settings.save(&self.root) {
                self.log.push(format!("Settings could not be saved: {e}"));
            }
            self.saved = self.settings.clone();
        }
    }

    fn busy(&self) -> bool {
        self.game_running || self.tool_running
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(
            RichText::new("VIctoryUnified")
                .size(22.0)
                .strong()
                .color(ACCENT),
        );
        ui.label(RichText::new(concat!("launcher ", env!("CARGO_PKG_VERSION"))).color(DIM));
        ui.add_space(18.0);
        for (page, name) in [
            (Page::Play, "Play"),
            (Page::GameOptions, "Game Options"),
            (Page::Tools, "Tools"),
        ] {
            let text = RichText::new(name).size(16.0);
            if ui
                .add_sized(
                    [170.0, 34.0],
                    egui::Button::selectable(self.page == page, text),
                )
                .clicked()
            {
                self.page = page;
            }
            ui.add_space(4.0);
        }
        ui.add_space(18.0);
        ui.separator();
        ui.label(RichText::new(format!("Preset: {}", self.settings.preset().name())).color(DIM));
        ui.label(RichText::new(summary(&self.settings)).color(DIM).small());
    }

    fn play_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Play");
        ui.add_space(8.0);
        ui.label(
            RichText::new("Game folder (your own dump, the folder with game_scarlett_master.exe)")
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.add_sized(
                [ui.available_width() - 110.0, 28.0],
                egui::TextEdit::singleline(&mut self.settings.game_dir),
            );
            if ui
                .add_sized([100.0, 28.0], egui::Button::new("Browse..."))
                .clicked()
                && let Some(dir) = rfd::FileDialog::new()
                    .set_title("The folder with game_scarlett_master.exe")
                    .pick_folder()
            {
                self.settings.game_dir = dir.display().to_string();
            }
        });
        let found = launch::is_game_dir(&self.settings.game_dir);
        let (incomplete, odd) =
            if found { launch::game_dir_report(&self.settings.game_dir) } else { (None, Vec::new()) };
        let ok = found && incomplete.is_none();
        if let Some(why) = &incomplete {
            ui.label(RichText::new(why).color(WARN));
        } else if found && !odd.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Game found, but some files look damaged or partly copied: {}. Copy them from your dump again if the game stops early.",
                    odd.join("; ")
                ))
                .color(WARN),
            );
        } else if self.settings.game_dir.trim().is_empty() {
            ui.label(
                RichText::new(
                    "Pick your game folder first. Your game files are only read, never changed.",
                )
                .color(WARN),
            );
        } else if !ok {
            ui.label(RichText::new("No game_scarlett_master.exe in that folder.").color(WARN));
        } else {
            ui.label(RichText::new("Game found.").color(ACCENT));
        }
        ui.add_space(14.0);
        ui.label(RichText::new("Preset").strong());
        ui.horizontal_wrapped(|ui| {
            for preset in Preset::PICKABLE {
                let selected = self.settings.preset() == preset;
                let frame = egui::Frame::group(ui.style())
                    .fill(if selected {
                        Color32::from_rgb(0x1f, 0x3a, 0x2c)
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .stroke(egui::Stroke::new(
                        if selected { 2.0_f32 } else { 1.0 },
                        if selected {
                            ACCENT
                        } else {
                            Color32::from_gray(70)
                        },
                    ))
                    .inner_margin(12.0);
                let response = frame
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(230.0);
                            ui.set_min_height(118.0);
                            ui.label(RichText::new(preset.name()).size(17.0).strong());
                            ui.add_space(4.0);
                            ui.label(RichText::new(preset.blurb()).small());
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if response.clicked() {
                    self.settings.apply(preset);
                }
            }
        });
        if self.settings.preset() == Preset::Custom {
            ui.label(
                RichText::new("Custom: your own mix (Game Options). A preset sets render scale, sync and threads only.").color(DIM),
            );
        }
        ui.add_space(14.0);
        ui.label(RichText::new(format!(
            "Upscaling: {}   Frame generation: {}",
            match self.settings.upscaler() {
                Upscaler::Fsr => "FSR",
                Upscaler::DlssNative => "DLSS (native Streamline)",
                Upscaler::DlssOptiScaler => "DLSS (OptiScaler)",
                Upscaler::Off => "off (full resolution)",
            },
            match self.settings.framegen() {
                FrameGen::Off => "off".to_owned(),
                FrameGen::OpticalFlow => format!("Lightweight Optical Flow {}x (experimental)", self.settings.get("VICTORY_OFG_X").unwrap_or("2")),
                FrameGen::OptiScaler => "OptiScaler 2x (End key)".to_owned(),
                FrameGen::SmoothMotion => "NVIDIA Smooth Motion".to_owned(),
                FrameGen::Dlss => format!("DLSS Frame Generation {}x", self.settings.get("VICTORY_FRAMEGEN_X").unwrap_or("2")),
            }
        )));
        ui.add_space(16.0);
        let label = if self.game_running {
            "Game running..."
        } else {
            "PLAY"
        };
        let button = egui::Button::new(
            RichText::new(label)
                .size(24.0)
                .strong()
                .color(Color32::BLACK),
        )
        .fill(ACCENT);
        if ui
            .add_enabled(ok && !self.busy(), button.min_size(egui::vec2(260.0, 56.0)))
            .clicked()
        {
            self.start_game();
        }
        ui.label(
            RichText::new(
                "The first start translates every shader once (a few minutes, 6 workers). \
            You confirm the start screens and legal notices yourself.",
            )
            .color(DIM)
            .small(),
        );
    }

    fn tools_page(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tools");
        ui.add_space(8.0);
        let free = !self.busy();
        if ui
            .add_enabled(
                free && launch::is_game_dir(&self.settings.game_dir),
                egui::Button::new("Translate every shader again (6 workers)")
                    .min_size(egui::vec2(300.0, 32.0)),
            )
            .clicked()
        {
            self.tool_running = true;
            launch::warm(self.root.clone(), self.settings.clone(), self.send.clone());
        }
        note(
            ui,
            "Done by itself on the first start. Run it after changing ray tracing or advanced variables.",
        );
        ui.add_space(8.0);
        if ui
            .add_enabled(
                free,
                egui::Button::new("Import a save (folder or .zip)...")
                    .min_size(egui::vec2(300.0, 32.0)),
            )
            .clicked()
        {
            let picked = rfd::FileDialog::new()
                .set_title("A save .zip (Cancel: pick a folder instead)")
                .add_filter("zip", &["zip"])
                .pick_file()
                .or_else(|| {
                    rfd::FileDialog::new()
                        .set_title("A save folder")
                        .pick_folder()
                });
            if let Some(source) = picked {
                self.tool_running = true;
                launch::import_save(self.root.clone(), source, self.send.clone());
            }
        }
        note(
            ui,
            "Your own saves are backed up to save-backups\\ first. The game must be closed.",
        );
        ui.add_space(8.0);
        if ui
            .add_enabled(free, egui::Button::new("Export saves (.zip)...").min_size(egui::vec2(300.0, 32.0)))
            .clicked()
            && let Some(destination) = rfd::FileDialog::new()
                .set_title("Save the saves as")
                .add_filter("zip", &["zip"])
                .set_file_name("VIctoryUnified-saves.zip")
                .save_file()
        {
            self.log.push(match saves::export(&self.root, &destination) {
                Ok(n) => format!("Exported {n} save files to {}", destination.display()),
                Err(e) => format!("Export failed: {e}"),
            });
        }
        note(ui, "A .zip of every Story Mode slot; Import takes it back, here or on another PC.");
        ui.add_space(8.0);
        if ui
            .add_enabled(
                free,
                egui::Button::new("Check Resizable BAR").min_size(egui::vec2(300.0, 32.0)),
            )
            .clicked()
        {
            self.tool_running = true;
            launch::check_rebar(self.send.clone());
        }
        note(
            ui,
            "Resizable BAR on (in the BIOS) took the prison from 59.8 to 48.8 ms a frame here.",
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (name, dir) in [
                ("Open logs", "logs"),
                ("Open saves", "data"),
                ("Open the install folder", ""),
            ] {
                if ui.button(name).clicked() {
                    let path = self.root.join(dir);
                    let _ = std::fs::create_dir_all(&path);
                    let _ = std::process::Command::new("explorer").arg(&path).spawn();
                }
            }
        });
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Messages").strong());
            if self.busy() {
                ui.spinner();
            }
            if ui.small_button("Copy").on_hover_text("Copy every message to the clipboard").clicked() {
                ui.ctx().copy_text(self.log.join("\n"));
                self.log.push("Messages copied to the clipboard.".into());
            }
            if ui.small_button("Clear").clicked() {
                self.log.clear();
            }
        });
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for line in &self.log {
                    ui.label(RichText::new(line).monospace().small());
                }
            });
    }
}

/// One line of what the settings are.
fn summary(s: &Settings) -> String {
    let scale = match s.get("VICTORY_RENDER_SCALE").and_then(|v| v.trim().parse::<f64>().ok()) {
        Some(v) if (v - 0.5).abs() < 1e-6 => "half".to_owned(),
        Some(v) => format!("{v}"),
        None => "2/3".to_owned(),
    };
    let cap = match s.get("VICTORY_FRAME_INTERVAL_MS").map(str::trim) {
        None | Some("33.333") => "30 fps".to_owned(),
        Some("16.667") => "60 fps".to_owned(),
        Some("8.333") => "120 fps".to_owned(),
        Some("1") => "no".to_owned(),
        Some(v) => format!("{v} ms"),
    };
    let on = |name| s.get(name).is_some_and(|v| v.trim() == "1");
    format!(
        "{scale} scale, {} draw threads{}, {cap} cap{}",
        s.get("VICTORY_THIN_THREADS").unwrap_or("8"),
        if on("VICTORY_SYNC_IN_PLACE") || on("VICTORY_SYNC_FINE") { ", fast sync" } else { "" },
        if on("VICTORY_BVH_BUILDER") { ", ray tracing" } else { "" },
    )
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.indent(text, |ui| {
        ui.label(RichText::new(text).color(DIM).small());
    });
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("nav")
            .exact_size(200.0)
            .resizable(false)
            .show_inside(ui, |ui| self.sidebar(ui));
        egui::Panel::bottom("log")
            .exact_size(150.0)
            .resizable(false)
            .show_inside(ui, |ui| self.log_panel(ui));
        egui::CentralPanel::default().show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.page {
                    Page::Play => self.play_page(ui),
                    Page::GameOptions => {
                        let cx = game_options::Context {
                            root: &self.root,
                            game_running: self.game_running,
                            smooth_motion_available: self.smooth_motion_available,
                            log: &mut self.log,
                        };
                        game_options::show(ui, &mut self.settings, &mut self.options, cx);
                    }
                    Page::Tools => self.tools_page(ui),
                });
        });
    }
}

fn initial_settings(root: &std::path::Path) -> Settings {
    if Settings::file(root).is_file() {
        return Settings::load(root);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
        && Settings::file(folder).is_file()
    {
        let settings = Settings::load(folder);
        let _ = std::fs::create_dir_all(root).and_then(|()| settings.save(root));
        return settings;
    }
    Settings::default()
}

fn main() -> eframe::Result {
    let root = payload::data_home().unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(1);
    });
    if std::env::args_os().any(|arg| arg == "--verify") {
        let result = payload::install(&root).and_then(|()| launch::verify(&root));
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VIctoryUnified")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([820.0, 560.0]),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "VIctoryUnified",
        options,
        Box::new(move |creation| {
            creation.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(App::new(root)))
        }),
    )
}
