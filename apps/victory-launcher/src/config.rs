//! The game's configuration: one text of `NAME=value` lines, the single source of
//! truth. The Environment Variables editor edits the text itself; every control on
//! the Game Options page reads its value from the text and writes back by changing
//! only its own line. Nothing is kept anywhere else, so the two cannot disagree, and
//! text the player is typing is never rewritten under the cursor.
//!
//! Lines: `NAME=value`, blank lines and `#` comments. Order is kept. A name given
//! twice: the last one counts (and is flagged).

use crate::vars;

/// One parsed line of the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line<'a> {
    Var { name: &'a str, value: &'a str },
    Blank,
    Comment,
    /// Not `NAME=value` (perhaps still being typed).
    Bad(&'a str),
}

pub fn parse(line: &str) -> Line<'_> {
    let t = line.trim();
    if t.is_empty() {
        return Line::Blank;
    }
    if t.starts_with('#') {
        return Line::Comment;
    }
    match t.split_once('=') {
        Some((name, value)) if is_name(name.trim()) => Line::Var { name: name.trim(), value: value.trim() },
        _ => Line::Bad(t),
    }
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !name.as_bytes()[0].is_ascii_digit()
}

/// The value of `name` (the last line that sets it), names matched ignoring case.
pub fn get<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().filter_map(|l| match parse(l) {
        Line::Var { name: n, value } if n.eq_ignore_ascii_case(name) => Some(value),
        _ => None,
    }).last()
}

/// Sets `name` to `value` (`None`: removes it). The line that counted is changed in
/// place, other lines of the same name are removed, a new name goes at the end;
/// every other line is left exactly as it was.
pub fn set(text: &mut String, name: &str, value: Option<&str>) {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let hits: Vec<usize> = lines.iter().enumerate().filter_map(|(i, l)| match parse(l) {
        Line::Var { name: n, .. } if n.eq_ignore_ascii_case(name) => Some(i),
        _ => None,
    }).collect();
    let keep = hits.last().copied();
    if keep.is_some_and(|i| hits.len() == 1 && value.is_some_and(|v| get(lines[i], name) == Some(v))) {
        return; // already so: the text is not touched
    }
    let mut out = String::with_capacity(text.len() + 32);
    for (i, line) in lines.iter().enumerate() {
        if hits.contains(&i) {
            if Some(i) == keep
                && let Some(v) = value
            {
                let end = if line.ends_with("\r\n") { "\r\n" } else if line.ends_with('\n') { "\n" } else { "" };
                out.push_str(&format!("{name}={v}{end}"));
            }
            continue;
        }
        out.push_str(line);
    }
    if keep.is_none()
        && let Some(v) = value
    {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&format!("{name}={v}\n"));
    }
    *text = out;
}

/// `pasted` merged into `text`: each name it sets replaces that name's value (in
/// place), new ones are added at the end; nothing else changes. How many were set.
pub fn merge(text: &mut String, pasted: &str) -> usize {
    let mut n = 0;
    for line in pasted.lines() {
        if let Line::Var { name, value } = parse(line) {
            set(text, name, Some(value));
            n += 1;
        }
    }
    n
}

/// The variables the game gets: each name once, with the value that counts, in the
/// order of first appearance. Names the launcher sets itself and ignored ones are left out.
pub fn effective(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Line::Var { name, value } = parse(line) {
            let upper = name.to_ascii_uppercase();
            if vars::LAUNCHER_OWNED.contains(&upper.as_str()) || vars::IGNORED.contains(&upper.as_str()) {
                continue;
            }
            match out.iter_mut().find(|(n, _)| *n == upper) {
                Some(slot) => slot.1 = value.to_owned(),
                None => out.push((upper, value.to_owned())),
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Note,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// 1-based line number.
    pub line: usize,
    pub severity: Severity,
    pub text: String,
}

/// What is wrong or worth knowing in `text`, by line. Errors stop PLAY.
pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut last: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut push = |line: usize, severity, text: String| issues.push(Issue { line, severity, text });
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        match parse(line) {
            Line::Blank | Line::Comment => {}
            Line::Bad(t) => push(n, Severity::Error, format!("not NAME=value: {}", t.chars().take(40).collect::<String>())),
            Line::Var { name, value } => {
                let upper = name.to_ascii_uppercase();
                if let Some(first) = last.insert(upper.clone(), n) {
                    push(n, Severity::Warning, format!("{upper} is also on line {first}: this line counts"));
                }
                if !upper.starts_with("VICTORY_") {
                    push(n, Severity::Warning, format!("{name} is not a VICTORY_ variable; passed to the game as it is"));
                } else if vars::LAUNCHER_OWNED.contains(&upper.as_str()) {
                    push(n, Severity::Warning, format!("{upper} is set by the launcher for each start; this line is ignored"));
                } else if vars::IGNORED.contains(&upper.as_str()) {
                    push(n, Severity::Warning, format!("{upper} (scripted key presses) is ignored"));
                } else if vars::NO_EFFECT.contains(&upper.as_str()) {
                    push(n, Severity::Warning, format!("{upper}: this build of the game does not read it (no effect)"));
                } else if let Some((_, instead)) = vars::OLD_MENU.iter().find(|(m, _)| *m == upper) {
                    push(n, Severity::Warning, format!("{upper} is the old F1 menu's; use {instead}"));
                } else if let Some(var) = vars::find(&upper) {
                    if let Err(why) = vars::check(var, value) {
                        push(n, Severity::Error, format!("{upper}={value}: {why}"));
                    } else if var.experimental {
                        push(n, Severity::Note, format!("{upper} is experimental"));
                    }
                } else {
                    push(n, Severity::Note, format!("{upper} has no control on this page; passed to the game as it is"));
                }
            }
        }
    }
    // The Game world densities act only through ScriptHook VI's plugin.
    let scripthook = get(text, "VICTORY_SCRIPTHOOK").is_some_and(|v| v.trim() == "1");
    if !scripthook {
        for (i, line) in text.lines().enumerate() {
            if let Line::Var { name, .. } = parse(line)
                && name.to_ascii_uppercase().starts_with("VICTORY_WORLD_")
            {
                issues.push(Issue {
                    line: i + 1,
                    severity: Severity::Warning,
                    text: format!("{name} needs ScriptHook VI on (VICTORY_SCRIPTHOOK=1) and its density plugin; without them it does nothing"),
                });
            }
        }
    }
    issues
}

/// What the game got from this launcher before the Game Options page: the start-up
/// defaults and fixes, half render scale, 60 fps, 6 draw-call threads.
pub fn defaults() -> String {
    [
        "# VIctoryUnified game configuration: one NAME=value a line.",
        "VICTORY_CONSOLE=series-s",
        "VICTORY_RENDER_SCALE=0.5",
        "VICTORY_FRAME_INTERVAL_MS=16.667",
        "VICTORY_THIN=1",
        "VICTORY_THIN_THREADS=6",
        "VICTORY_AMBIENT=0.8",
        "VICTORY_AMBIENT_AIR=1.5",
        "VICTORY_TEXTURE_NO_WAIT=1",
        "VICTORY_RELAY=2",
        "VICTORY_RELAY_COPY=1",
        "VICTORY_WIDE_BACK=1",
        "VICTORY_CARD_REHASH_RUNS=1",
        "VICTORY_JOIN_COPIES=1",
        "VICTORY_JOIN_PARTS=8",
        "VICTORY_INDIRECT_WINDOW=1",
        "VICTORY_INDIRECT_BATCH=2",
        "VICTORY_CARD_STEPS=2",
        "VICTORY_CARD_AWAKE=1",
        "VICTORY_CARD_BUFFERS_MIN_KB=64",
        "VICTORY_CARD_BUFFERS_MB=1536",
        "VICTORY_WINDOWS_BAR_MB=1024",
        "VICTORY_MAP_THREADS=1",
        "VICTORY_SHOW_AFTER=1",
        "VICTORY_UPLOAD_AHEAD=1",
        "VICTORY_LEVELS_ON_DEMAND=0",
        "VICTORY_TEXBACK_ASYNC=0",
        "VICTORY_F16_NEAREST=1",
        "VICTORY_WAVE64_PAIRED=1",
        "VICTORY_E5_TARGETS=r11g11b10",
        "VICTORY_LOG=warn",
        "",
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_changes_only_its_own_line() {
        let mut t = "# mine\nVICTORY_AMBIENT=0.8\nVICTORY_RELAY=2\nMY_TOOL=yes\n".to_owned();
        set(&mut t, "VICTORY_RELAY", Some("1"));
        assert_eq!(t, "# mine\nVICTORY_AMBIENT=0.8\nVICTORY_RELAY=1\nMY_TOOL=yes\n");
        set(&mut t, "VICTORY_VSYNC", Some("1"));
        assert_eq!(t, "# mine\nVICTORY_AMBIENT=0.8\nVICTORY_RELAY=1\nMY_TOOL=yes\nVICTORY_VSYNC=1\n");
        set(&mut t, "VICTORY_AMBIENT", None);
        assert_eq!(t, "# mine\nVICTORY_RELAY=1\nMY_TOOL=yes\nVICTORY_VSYNC=1\n");
    }

    #[test]
    fn setting_a_duplicated_name_leaves_one_line() {
        let mut t = "VICTORY_THIN=1\nVICTORY_RELAY=2\nVICTORY_THIN=0\n".to_owned();
        assert_eq!(get(&t, "VICTORY_THIN"), Some("0"));
        set(&mut t, "VICTORY_THIN", Some("1"));
        assert_eq!(t, "VICTORY_RELAY=2\nVICTORY_THIN=1\n");
    }

    #[test]
    fn an_unchanged_value_does_not_touch_the_text() {
        let mut t = "VICTORY_RELAY = 2\r\n".to_owned();
        set(&mut t, "VICTORY_RELAY", Some("2"));
        assert_eq!(t, "VICTORY_RELAY = 2\r\n");
        set(&mut t, "VICTORY_RELAY", Some("0"));
        assert_eq!(t, "VICTORY_RELAY=0\r\n");
    }

    #[test]
    fn half_typed_lines_are_kept_and_flagged_not_lost() {
        let t = "VICTORY_RELAY=2\nVICTORY_JOIN_PAR\nVICTORY_JOIN_PARTS=\n";
        assert_eq!(get(t, "VICTORY_RELAY"), Some("2"));
        let issues = check(t);
        assert!(issues.iter().any(|i| i.line == 2 && i.severity == Severity::Error));
        assert!(issues.iter().any(|i| i.line == 3 && i.severity == Severity::Error));
        assert_eq!(effective(t).len(), 2);
    }

    #[test]
    fn pasting_a_configuration_updates_every_name_it_has() {
        let mut t = defaults();
        let n = merge(&mut t, "VICTORY_AMBIENT=1\nVICTORY_CARD_STEPS=1\nVICTORY_JOIN_PARTS=4\nVICTORY_RELAY=2\nVICTORY_TEXTURE_NO_WAIT=0\nVICTORY_THIN=0\nNEW_ONE=x\n");
        assert_eq!(n, 7);
        for (k, v) in [("VICTORY_AMBIENT", "1"), ("VICTORY_CARD_STEPS", "1"), ("VICTORY_JOIN_PARTS", "4"), ("VICTORY_TEXTURE_NO_WAIT", "0"), ("VICTORY_THIN", "0"), ("NEW_ONE", "x")] {
            assert_eq!(get(&t, k), Some(v), "{k}");
        }
        assert_eq!(t.lines().filter(|l| l.starts_with("VICTORY_THIN=")).count(), 1);
    }

    #[test]
    fn the_game_gets_each_name_once_and_never_launcher_paths() {
        let t = "VICTORY_THIN=1\nVICTORY_GAME_DIR=C:\\x\nVICTORY_KEYS=0:Enter\nVICTORY_THIN=0\nvictory_relay=1\n";
        assert_eq!(effective(t), [("VICTORY_THIN".to_owned(), "0".to_owned()), ("VICTORY_RELAY".to_owned(), "1".to_owned())]);
        let issues = check(t);
        assert!(issues.iter().any(|i| i.text.contains("set by the launcher")));
        assert!(issues.iter().any(|i| i.text.contains("ignored")));
    }

    #[test]
    fn densities_without_scripthook_are_flagged() {
        let off = check("VICTORY_WORLD_PED_DENSITY=0.5\n");
        assert!(off.iter().any(|i| i.severity == Severity::Warning && i.text.contains("needs ScriptHook VI")));
        assert!(check("VICTORY_WORLD_PED_DENSITY=1.5\n").iter().any(|i| i.severity == Severity::Error));
        let on = check("VICTORY_SCRIPTHOOK=1\nVICTORY_WORLD_PED_DENSITY=0.5\nVICTORY_WORLD_TRAFFIC_DENSITY=0\n");
        assert!(on.iter().all(|i| !i.text.contains("needs ScriptHook VI") && i.severity != Severity::Error));
    }

    #[test]
    fn invalid_values_and_dead_or_old_variables_are_named() {
        let issues = check("VICTORY_RELAY=7\nVICTORY_WATER_LIGHT=1\nVICTORY_MENU_DLSS=performance\nVICTORY_AMBIENT_MOST=4\n");
        assert_eq!(issues[0].severity, Severity::Error);
        assert!(issues[1].text.contains("does not read it"));
        assert!(issues[2].text.contains("old F1 menu"));
        assert!(issues[3].text.contains("no control"));
        assert!(check(&defaults()).iter().all(|i| i.severity != Severity::Error));
    }
}
