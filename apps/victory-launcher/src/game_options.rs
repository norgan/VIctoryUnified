//! The Game Options page: a control for each game variable the launcher knows, by
//! category, and below them the Environment Variables editor. Both show the same
//! text, `Settings::config` (`crate::config`): a control reads its value from the
//! text each frame and, only when the player changes it, rewrites its own line; the
//! editor edits the text directly. No copy is kept, so nothing has to be applied or
//! synchronised, and the text is never rewritten while it is being typed in.

use eframe::egui::{self, Color32, RichText};

use crate::config::{self, Severity};
use crate::settings::{FrameGen, Settings, Upscaler};
use crate::vars::{self, Impact, Kind, Var};

const DIM: Color32 = Color32::from_gray(150);
const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x29);
const ERROR: Color32 = Color32::from_rgb(0xf0, 0x5a, 0x4a);
const ACCENT: Color32 = Color32::from_rgb(0x3d, 0xd6, 0x8c);

/// What the page keeps between frames (not settings).
#[derive(Default)]
pub struct State {
    /// The configuration before the last import, paste, reset or profile load.
    undo: Option<String>,
    profile_name: String,
}

pub struct Context<'a> {
    pub root: &'a std::path::Path,
    pub game_running: bool,
    pub smooth_motion_available: bool,
    pub log: &'a mut Vec<String>,
}

pub fn show(ui: &mut egui::Ui, s: &mut Settings, state: &mut State, cx: Context<'_>) {
    ui.heading("Game Options");
    ui.label(RichText::new(
        "Every setting is a line in Environment Variables at the bottom of this page: change either, the other follows. \
        They apply when the game starts.",
    ).color(DIM).small());
    if cx.game_running {
        ui.label(RichText::new("The game is running: changes apply the next time you press Play.").color(WARN));
    }
    profiles(ui, s, state, cx.log);
    let issues = config::check(&s.config);
    for &(category, open) in vars::CATEGORIES {
        let header = egui::CollapsingHeader::new(RichText::new(category).strong()).default_open(open);
        header.show(ui, |ui| {
            match category {
                "DLSS and upscaling" => upscaler(ui, s),
                "Frame Generation" => framegen(ui, s, cx.smooth_motion_available, cx.root),
                "Game world" => {
                    let installed = cx.root.join("scripthook").join("shvi").join("plugins").join("victory_density.asi").is_file();
                    ui.label(RichText::new(
                        "Changes the game itself through ScriptHook VI, which you build and install yourself (it is not part of \
                        VIctoryUnified's releases). Offline Story Mode only. Lower densities mean fewer people and cars to draw.",
                    ).color(DIM).small());
                    if !installed && s.get("VICTORY_SCRIPTHOOK_DIR").is_none() {
                        ui.label(RichText::new("The density plugin (scripthook\\shvi\\plugins\\victory_density.asi) is not installed here.").color(WARN).small());
                    }
                }
                _ => {}
            }
            egui::Grid::new(category).num_columns(2).spacing([14.0, 4.0]).striped(false).show(ui, |ui| {
                for var in vars::VARS.iter().filter(|v| v.category == category) {
                    if hidden(s, var) {
                        continue;
                    }
                    row(ui, s, var, &issues);
                }
            });
            if category == "Controls" && ui.button("Edit key bindings (bindings.ini)").clicked() {
                let file = cx.root.join("bindings.ini");
                if let Err(e) = std::process::Command::new("notepad").arg(&file).spawn() {
                    cx.log.push(format!("Could not open {}: {e}", file.display()));
                }
            }
        });
    }
    ui.add_space(10.0);
    editor(ui, s, state, &issues, cx.log);
}

/// Shown by the choices above them, or not used with these settings.
fn hidden(s: &Settings, var: &Var) -> bool {
    match var.name {
        "VICTORY_DLSS" | "VICTORY_FRAMEGEN" => true,
        "VICTORY_OFG_X" | "VICTORY_OFG_PRESET" | "VICTORY_OFG_SCALE" | "VICTORY_OFG_PACING" | "VICTORY_OFG_TRACE" => s.framegen() != FrameGen::OpticalFlow,
        "VICTORY_MENU_X_RES" => s.get("VICTORY_CONSOLE").map(str::trim) != Some("series-x"),
        _ => false,
    }
}

fn upscaler(ui: &mut egui::Ui, s: &mut Settings) {
    let mut choice = s.upscaler();
    ui.horizontal_wrapped(|ui| {
        ui.label("Upscaler:");
        ui.radio_value(&mut choice, Upscaler::Off, "Off").on_hover_text("Full resolution with the game's own anti-aliasing: sharpest, slowest.");
        ui.radio_value(&mut choice, Upscaler::Fsr, "AMD FSR").on_hover_text("With a PC FSR DLL in the install's fsr folder; else the game's own upscaler.");
        ui.radio_value(&mut choice, Upscaler::DlssNative, "NVIDIA DLSS (native)").on_hover_text("RTX cards. NVIDIA Streamline is downloaded and checked on first use.");
        ui.radio_value(&mut choice, Upscaler::DlssOptiScaler, "DLSS (OptiScaler)").on_hover_text("RTX cards, through OptiScaler (a launcher tool, set up on first use).");
    });
    if choice != s.upscaler() {
        s.set_upscaler(choice);
    }
    if s.upscaler() == Upscaler::DlssOptiScaler {
        ui.label(RichText::new("OptiScaler is a launcher tool, not a game variable: it does not show in the editor.").color(DIM).small());
    }
}

fn framegen(ui: &mut egui::Ui, s: &mut Settings, smooth_available: bool, root: &std::path::Path) {
    let mut choice = s.framegen();
    ui.horizontal_wrapped(|ui| {
        ui.label("Frame generation:");
        ui.radio_value(&mut choice, FrameGen::Off, "Off");
        ui.radio_value(&mut choice, FrameGen::Dlss, "DLSS Frame Generation").on_hover_text("RTX 40/50. Sets async submit on and thin lists off (shown below).");
        ui.radio_value(&mut choice, FrameGen::OpticalFlow, "Lightweight Optical Flow (experimental)")
            .on_hover_text("Experimental. Defaults to 2x with the Performance preset. Supports native DLSS upscaling.");
        ui.radio_value(&mut choice, FrameGen::OptiScaler, "FSR (OptiScaler)").on_hover_text("2x; the End key toggles it in game.");
        if smooth_available {
            ui.radio_value(&mut choice, FrameGen::SmoothMotion, "NVIDIA Smooth Motion").on_hover_text("The driver's own; needs administrator rights to turn on.");
        }
    });
    if choice != s.framegen() {
        s.set_framegen(choice);
    }
    if s.framegen() == FrameGen::OpticalFlow && s.upscaler() == Upscaler::DlssOptiScaler {
        ui.label("Choose NVIDIA DLSS (native), AMD FSR, or Off for Lightweight Optical Flow.");
    }
    if s.framegen() == FrameGen::OptiScaler {
        ui.checkbox(&mut s.framegen_at_start, "On from the start (otherwise End turns it on)");
    }
    let no_fsr_dll = s.get("VICTORY_FSR_DLL").is_none() && !root.join("fsr").join("amd_fidelityfx_upscaler_dx12.dll").is_file();
    if s.framegen() == FrameGen::Dlss && (s.upscaler() == Upscaler::Off || (s.upscaler() == Upscaler::Fsr && no_fsr_dll)) {
        ui.label(RichText::new(
            "DLSS Frame Generation takes its depth and motion vectors from the upscaler. With upscaling off, or FSR without a PC FSR DLL (the game's own upscaler is used then), it has none: choose NVIDIA DLSS (native) above.",
        ).color(WARN).small());
    }
}

/// One variable: its name and notes, then its control.
fn row(ui: &mut egui::Ui, s: &mut Settings, var: &'static Var, issues: &[config::Issue]) {
    let value = s.get(var.name).map(str::to_owned);
    ui.vertical(|ui| {
        ui.set_max_width(330.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(var.label).on_hover_text(var.name);
            for impact in var.impact {
                let colour = match impact {
                    Impact::Performance => ACCENT,
                    Impact::Quality => Color32::from_rgb(0x6c, 0xa8, 0xf0),
                    Impact::Stability => WARN,
                };
                ui.label(RichText::new(impact.name()).small().color(colour));
            }
            if var.experimental {
                ui.label(RichText::new("experimental").small().color(WARN));
            }
        });
        let mut help = var.help.to_owned();
        if var.shaders {
            help.push_str(" Changing it translates the shaders again at the next start.");
        }
        ui.label(RichText::new(help).small().color(DIM));
        let wrong = value.as_deref().and_then(|v| vars::check(var, v).err());
        if let Some(why) = &wrong {
            ui.label(RichText::new(format!("{}={}: {why}", var.name, value.as_deref().unwrap_or(""))).small().color(ERROR));
        } else if issues.iter().any(|i| i.severity == Severity::Warning && i.text.starts_with(&format!("{} is also on line", var.name))) {
            ui.label(RichText::new("Set on more than one line: the last one counts.").small().color(WARN));
        }
    });
    ui.horizontal(|ui| {
        control(ui, s, var, value.as_deref());
        if value.is_some() {
            if ui.small_button("x").on_hover_text(format!("Remove {}: the game uses its own default ({})", var.name, var.unset)).clicked() {
                s.set(var.name, None);
            }
        } else {
            ui.label(RichText::new(format!("not set: {}", var.unset)).small().color(DIM));
        }
    });
    ui.end_row();
}

fn control(ui: &mut egui::Ui, s: &mut Settings, var: &'static Var, value: Option<&str>) {
    let valid = value.is_none_or(|v| vars::check(var, v).is_ok());
    match var.kind {
        Kind::Switch(on) => {
            let mut checked = on.is_on(value);
            let label = if checked { "On" } else { "Off" };
            if ui.checkbox(&mut checked, label).changed() {
                s.set(var.name, if checked { Some("1") } else { on.off() });
            }
        }
        Kind::Choice(values) => {
            let shown = match value {
                Some(v) => values.iter().find(|(x, _)| x.eq_ignore_ascii_case(v.trim())).map_or_else(|| format!("{v} (invalid)"), |(_, l)| (*l).to_owned()),
                None => format!("Not set ({})", var.unset),
            };
            let mut picked: Option<Option<&str>> = None;
            egui::ComboBox::from_id_salt(var.name).selected_text(shown).width(190.0).show_ui(ui, |ui| {
                if ui.selectable_label(value.is_none(), format!("Not set ({})", var.unset)).clicked() {
                    picked = Some(None);
                }
                for (x, label) in values {
                    if ui.selectable_label(value.is_some_and(|v| v.trim().eq_ignore_ascii_case(x)), *label).clicked() {
                        picked = Some(Some(*x));
                    }
                }
            });
            if let Some(p) = picked {
                s.set(var.name, p);
            }
        }
        Kind::Int { min, max } => match value.and_then(|v| v.trim().parse::<i64>().ok()).filter(|_| valid) {
            Some(mut n) => {
                if ui.add(egui::DragValue::new(&mut n).range(min..=max).speed(0.2)).changed() {
                    s.set(var.name, Some(&n.to_string()));
                }
            }
            None => {
                let start = var.unset.split_whitespace().next().and_then(|t| t.parse::<i64>().ok()).unwrap_or(min).clamp(min, max);
                if ui.button(if value.is_some() { "Fix" } else { "Set" }).on_hover_text(format!("Set to {start}")).clicked() {
                    s.set(var.name, Some(&start.to_string()));
                }
            }
        },
        Kind::Float { .. } if var.name == "VICTORY_FRAME_INTERVAL_MS" => frame_cap(ui, s, value, valid),
        Kind::Float { min, max } => {
            let number = value.and_then(|v| v.trim().parse::<f64>().ok()).filter(|_| valid);
            match number {
                Some(mut n) => {
                    let step = if max - min <= 1.5 { 0.05 } else { 0.1 };
                    if ui.add(egui::Slider::new(&mut n, min..=max).step_by(step)).changed() {
                        s.set(var.name, Some(&float(n)));
                    }
                }
                None if value.is_some_and(|v| v.trim().starts_with("constant:")) && valid => {
                    ui.label(RichText::new(value.unwrap_or("")).monospace());
                }
                None => {
                    let start = if var.name == "VICTORY_RENDER_SCALE" { 0.5 } else { 1.0f64.clamp(min, max) };
                    if ui.button(if value.is_some() { "Fix" } else { "Set" }).on_hover_text(format!("Set to {}", float(start))).clicked() {
                        s.set(var.name, Some(&float(start)));
                    }
                }
            }
        }
        Kind::Text => {
            let mut text = value.unwrap_or("").to_owned();
            let edit = egui::TextEdit::singleline(&mut text).desired_width(190.0).hint_text(var.unset);
            if ui.add(edit).changed() {
                let t = text.trim();
                s.set(var.name, (!t.is_empty()).then_some(t));
            }
        }
    }
}

/// The frame-rate cap as frames a second.
fn frame_cap(ui: &mut egui::Ui, s: &mut Settings, value: Option<&str>, valid: bool) {
    const CAPS: [(&str, &str); 4] = [("33.333", "30 fps (the game's own)"), ("16.667", "60 fps"), ("8.333", "120 fps"), ("1", "No cap")];
    let shown = match value {
        None => "Not set (30 fps)".to_owned(),
        Some(v) if !valid => format!("{v} (invalid)"),
        Some(v) => CAPS.iter().find(|(x, _)| *x == v.trim()).map_or_else(
            || v.trim().parse::<f64>().ok().filter(|ms| *ms > 0.0).map_or(format!("{v} ms"), |ms| format!("{:.0} fps ({v} ms)", 1000.0 / ms)),
            |(_, l)| (*l).to_owned(),
        ),
    };
    let mut picked = None;
    egui::ComboBox::from_id_salt("VICTORY_FRAME_INTERVAL_MS").selected_text(shown).width(190.0).show_ui(ui, |ui| {
        for (x, label) in CAPS {
            if ui.selectable_label(value.is_some_and(|v| v.trim() == x), label).clicked() {
                picked = Some(x);
            }
        }
    });
    if let Some(x) = picked {
        s.set("VICTORY_FRAME_INTERVAL_MS", Some(x));
    }
}

/// A number as the editor shows it: two decimals at most, one at least (0.5, 1.0, 0.75).
fn float(n: f64) -> String {
    let t = format!("{n:.2}");
    let t = t.trim_end_matches('0');
    if t.ends_with('.') { format!("{t}0") } else { t.to_owned() }
}

fn profiles(ui: &mut egui::Ui, s: &mut Settings, state: &mut State, log: &mut Vec<String>) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Profile:");
        let mut load = None;
        egui::ComboBox::from_id_salt("profiles").selected_text("Load a saved profile...").width(200.0).show_ui(ui, |ui| {
            for name in s.profiles.keys() {
                if ui.selectable_label(false, name).clicked() {
                    load = Some(name.clone());
                }
            }
            if s.profiles.is_empty() {
                ui.label(RichText::new("none saved yet").color(DIM));
            }
        });
        if let Some(name) = load
            && let Some(text) = s.profiles.get(&name).cloned()
        {
            state.undo = Some(std::mem::replace(&mut s.config, text));
            state.profile_name = name.clone();
            log.push(format!("Profile \"{name}\" loaded (Undo puts the previous configuration back)."));
        }
        ui.add(egui::TextEdit::singleline(&mut state.profile_name).hint_text("profile name").desired_width(140.0));
        let name = state.profile_name.trim().to_owned();
        if ui.add_enabled(!name.is_empty(), egui::Button::new("Save as profile")).clicked() {
            s.profiles.insert(name.clone(), s.config.clone());
            log.push(format!("Profile \"{name}\" saved."));
        }
        if ui.add_enabled(s.profiles.contains_key(&name), egui::Button::new("Delete profile")).clicked() {
            s.profiles.remove(&name);
            log.push(format!("Profile \"{name}\" deleted."));
        }
    });
}

fn editor(ui: &mut egui::Ui, s: &mut Settings, state: &mut State, issues: &[config::Issue], log: &mut Vec<String>) {
    ui.label(RichText::new("Environment Variables").strong().size(16.0));
    ui.label(RichText::new(
        "NAME=value, one a line; # starts a comment. Lines without a control here are passed to the game as they are. \
        Removing a line gives that setting back to the game's own default.",
    ).color(DIM).small());
    ui.horizontal_wrapped(|ui| {
        if ui.button("Copy All Variables").clicked() {
            ui.ctx().copy_text(s.config.clone());
            log.push("Configuration copied to the clipboard.".into());
        }
        if ui.button("Paste Configuration").on_hover_text("Each variable in the clipboard replaces or adds that line; the rest stays.").clicked() {
            match clipboard_text() {
                Some(text) => {
                    let before = s.config.clone();
                    let n = config::merge(&mut s.config, &text);
                    if n > 0 {
                        state.undo = Some(before);
                    }
                    log.push(format!("Pasted {n} variable(s) from the clipboard."));
                }
                None => log.push("The clipboard has no text.".into()),
            }
        }
        if ui.button("Import Configuration...").clicked()
            && let Some(file) = rfd::FileDialog::new().add_filter("configuration", &["env", "txt", "cfg"]).pick_file()
        {
            match std::fs::read_to_string(&file) {
                Ok(text) => {
                    state.undo = Some(std::mem::replace(&mut s.config, text.trim_start_matches('\u{feff}').replace("\r\n", "\n")));
                    log.push(format!("Configuration imported from {} (Undo puts the previous one back).", file.display()));
                }
                Err(e) => log.push(format!("Could not read {}: {e}", file.display())),
            }
        }
        if ui.button("Export Configuration...").clicked()
            && let Some(file) = rfd::FileDialog::new().add_filter("configuration", &["env", "txt"]).set_file_name("victory.env").save_file()
        {
            log.push(match std::fs::write(&file, &s.config) {
                Ok(()) => format!("Configuration exported to {}", file.display()),
                Err(e) => format!("Could not write {}: {e}", file.display()),
            });
        }
        if ui.button("Reset to Defaults").clicked() {
            state.undo = Some(std::mem::replace(&mut s.config, config::defaults()));
            log.push("Configuration reset to the defaults (Undo puts the previous one back).".into());
        }
        if ui.add_enabled(state.undo.is_some(), egui::Button::new("Undo")).clicked()
            && let Some(previous) = state.undo.take()
        {
            s.config = previous;
            log.push("Previous configuration put back.".into());
        }
    });
    egui::ScrollArea::vertical().id_salt("environment").max_height(320.0).show(ui, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut s.config)
                .code_editor()
                .desired_rows(16)
                .desired_width(f32::INFINITY)
                .hint_text("VICTORY_RELAY=2"),
        );
    });
    let errors = issues.iter().filter(|i| i.severity == Severity::Error).count();
    let warnings = issues.iter().filter(|i| i.severity == Severity::Warning).count();
    ui.label(match (errors, warnings) {
        (0, 0) => RichText::new("No problems.").color(ACCENT).small(),
        (0, w) => RichText::new(format!("{w} warning(s).")).color(WARN).small(),
        (e, _) => RichText::new(format!("{e} error(s): PLAY waits until they are fixed.")).color(ERROR).small(),
    });
    for issue in issues {
        let colour = match issue.severity {
            Severity::Error => ERROR,
            Severity::Warning => WARN,
            Severity::Note => DIM,
        };
        ui.label(RichText::new(format!("line {}: {}", issue.line, issue.text)).color(colour).small());
    }
}

/// The clipboard's text (Windows).
fn clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    // SAFETY: the clipboard is opened and closed here; the handle's memory is read
    // while locked, up to its terminating zero.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 || OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if !handle.is_null() {
            let p = GlobalLock(handle).cast::<u16>();
            if !p.is_null() {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                text = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_short() {
        assert_eq!(float(0.5), "0.5");
        assert_eq!(float(1.0), "1.0");
        assert_eq!(float(0.75), "0.75");
        assert_eq!(float(0.80000001), "0.8");
    }
}
