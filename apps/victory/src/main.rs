//! `victory`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

mod census;
mod inspect;
#[cfg(all(windows, feature = "diagnostics"))]
mod replay;
mod run;
#[cfg(windows)]
mod params;
#[cfg(windows)]
mod scripthook_host;
mod shader;
mod session_settings;
#[cfg(windows)]
mod smooth_motion;
mod translate;
#[cfg(windows)]
mod warm;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "victory",
    version,
    about = "Run an Xbox Series title natively on Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the configured
    /// game and test-title directories.
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`VICTORY_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
        /// Warm the run's shader cache: a file of shader hashes (the 16
        /// hex digits a run's log names a shader by, anywhere in a line);
        /// the containers with those hashes are translated into the
        /// cache and nothing else is done. Set `VICTORY_HOST_WAVE` and
        /// `VICTORY_VIEW_LIMIT` to what the run's log says of the host.
        #[arg(long)]
        warm: Option<PathBuf>,
    },
    /// Translate every shader found (as `translate` finds them) into the
    /// shader cache, so that no run has to: a few minutes, once per change
    /// of the translator.
    Shaders {
        paths: Vec<PathBuf>,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// NVIDIA Smooth Motion (the driver's frame generation, RTX 40/50) for victory.exe:
    /// `status`, `on` or `off`. Writes only its two settings into the driver profile that
    /// holds victory.exe.
    /// DLSS Frame Generation's check without the title (Streamline, from
    /// shuffl3r/victory-nvidia): whether Streamline loads and what this GPU
    /// supports; with --present, three seconds of presents with frame
    /// generation on stand-in depth and motion vectors.
    #[cfg(windows)]
    UpscalerCheck {
        /// The output size, `<width>x<height>`.
        #[arg(long, default_value = "1920x1080")]
        output: String,
        /// Make the host device and run DLSS on it.
        #[arg(long)]
        device: bool,
        /// Present for three seconds with frame generation (with --device).
        #[arg(long)]
        present: bool,
    },
    #[cfg(windows)]
    SmoothMotion {
        /// status, on or off
        what: String,
    },
    /// Make the host pipelines of every pipeline the title ever created
    /// (runs with `VICTORY_PIPELINE_BOOK=1` write them down), so that the
    /// driver's cache on disk has them before a run needs one: once per change
    /// of the translator or the driver. Goes on where it was stopped.
    #[cfg(windows)]
    Warm {
        /// Processes at once (default: two thirds of the logical cores).
        #[arg(long)]
        jobs: Option<usize>,
        /// At most this many pipelines.
        #[arg(long)]
        limit: Option<usize>,
        /// Those made before too.
        #[arg(long)]
        again: bool,
        /// Only the pipelines earlier runs drew with.
        #[arg(long)]
        used: bool,
        /// (What the processes it starts are given.)
        #[arg(long, hide = true)]
        these: Option<String>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// The console model the title sees (device type, memory).
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Start a title from PalmVI or another external launcher.
    Play {
        exe: PathBuf,
        #[arg(long)]
        series_s: bool,
        #[arg(long = "set", value_name = "NAME=VALUE")]
        settings: Vec<String>,
        #[arg(long)]
        dlss: Option<String>,
        #[arg(long)]
        res: Option<String>,
        #[arg(long)]
        fg_type: Option<String>,
        #[arg(long)]
        framegen: Option<u32>,
        #[arg(long)]
        fps: Option<u32>,
    },
    /// Run a captured frame's GPU work again (diagnostics builds; see
    /// docs/replay.md).
    #[cfg(all(windows, feature = "diagnostics"))]
    Replay(replay::Replay),
    /// Show the resolved configuration and check it.
    Config,
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

/// For profile-guided optimization (`--features pgo`, with `-Cprofile-generate`): the profile
/// is written by LLVM's runtime at a clean exit, and a game session ends when the window is
/// closed or the process ended; so a thread writes it every `VICTORY_PGO_DUMP_SECS` seconds
/// (default 20) and the last write before the end is what is merged.
/// The global allocator (`mimalloc` feature, on by default): the Windows heap took about a
/// quarter of the submitting thread's samples (allocations, frees, its lock).
#[cfg(feature = "mimalloc")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "pgo")]
fn pgo_dumps() {
    unsafe extern "C" {
        fn __llvm_profile_write_file() -> i32;
    }
    let every = std::env::var("VICTORY_PGO_DUMP_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(20u64);
    let _ = std::thread::Builder::new().name("victory-pgo".into()).spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(every));
            // SAFETY: LLVM's profiling runtime, linked by -Cprofile-generate.
            unsafe { __llvm_profile_write_file() };
        }
    });
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.command {
        Command::Run { execute: true, console, .. } => {
            let explicit = std::env::args().any(|arg| arg == "--console" || arg.starts_with("--console="));
            session_settings::apply(&[], explicit.then(|| if matches!(console, Console::SeriesS) { "series-s" } else { "series-x" }))?;
        }
        Command::Play { series_s, settings, dlss, res, fg_type, framegen, fps, .. } => {
            let mut input = Vec::new();
            if let Some(value) = dlss { input.push(format!("VICTORY_MENU_DLSS={value}")); }
            if let Some(value) = res { input.push(format!("VICTORY_MENU_RES={value}")); }
            if let Some(value) = fg_type { input.push(format!("VICTORY_MENU_FG_TYPE={value}")); }
            if let Some(value) = framegen { input.push(format!("VICTORY_MENU_FRAMEGEN={value}")); }
            if let Some(value) = fps { input.push(format!("VICTORY_MENU_FPS={value}")); }
            input.extend(settings.iter().cloned());
            session_settings::apply(&input, series_s.then_some("series-s"))?;
        }
        Command::Shaders { .. } | Command::Config => session_settings::apply(&[], None)?,
        #[cfg(windows)]
        Command::Warm { .. } => session_settings::apply(&[], None)?,
        _ => {}
    }
    victory_core::logging::init("info");
    #[cfg(feature = "pgo")]
    pgo_dumps();
    #[cfg(all(windows, feature = "diagnostics"))]
    if victory_hle::modules::audio::capture::child() { return Ok(()); }
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
            warm,
        } => {
            // `VICTORY_VIEW_LIMIT=<null slot>`: translate as on a host whose view heap is capped
            if let Some(n) = std::env::var("VICTORY_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                victory_shader::emit::set_view_heap_limit(n);
            }
            // `VICTORY_HOST_WAVE=32`: translate as for a GPU whose waves are at most 32 lanes
            if let Some(n) = std::env::var("VICTORY_HOST_WAVE").ok().and_then(|v| v.parse().ok()) {
                victory_shader::emit::set_host_max_wave(n);
            }
            if let Some(file) = warm {
                return translate::warm(paths, &file, Some(6));
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::Shaders { paths, .. } => translate::precompile(paths, Some(6)),
        #[cfg(windows)]
        Command::SmoothMotion { what } => smooth_motion::run(&what),
        #[cfg(windows)]
        Command::UpscalerCheck { output, device, present } => {
            let size = output
                .split_once(['x', 'X'])
                .and_then(|(w, h)| Some([w.trim().parse().ok()?, h.trim().parse().ok()?]))
                .ok_or_else(|| anyhow::anyhow!("--output {output}: not <width>x<height>"))?;
            for line in victory_hle::streamline::check(size, device || present, present) {
                println!("{line}");
            }
            Ok(())
        }
        #[cfg(windows)]
        Command::Warm { limit, again, used, these, .. } => warm::run(Some(6), limit, again, used, these),
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            title_args,
        } => {
            victory_hle::runtime::set_title_args(title_args);
            run::run(&exe, unimplemented, strict, execute, effective_console(console))
        }
        Command::Play { exe, .. } => {
            run::run(&exe, Unimplemented::Trap, false, true, effective_console(Console::SeriesX))
        }
        #[cfg(all(windows, feature = "diagnostics"))]
        Command::Replay(options) => replay::run(options),
        Command::Config => show_config(),
    }
}

fn effective_console(fallback: Console) -> Console {
    match std::env::var("VICTORY_CONSOLE").as_deref() {
        Ok("series-s") => Console::SeriesS,
        Ok("series-x") => Console::SeriesX,
        _ => fallback,
    }
}

fn show_config() -> Result<()> {
    let cfg = victory_core::Config::load()?;
    let status = |p: &Option<PathBuf>| match p {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!(
        "config file : {}",
        cfg.source
            .as_ref()
            .map_or("(none)".into(), |p| p.display().to_string())
    );
    println!("game_dir    : {}", status(&cfg.game_dir));
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for t in &cfg.test_titles {
        println!("test_title  : {}", status(&Some(t.clone())));
    }
    for p in cfg
        .game_dir
        .iter()
        .chain(&cfg.test_titles)
        .chain([&cfg.cache_dir, &cfg.data_dir])
    {
        if let Err(e) = victory_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

/// Paths given on the command line, or the configured game + test titles.
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let cfg = victory_core::Config::load()?;
    let all: Vec<PathBuf> = cfg.game_dir.into_iter().chain(cfg.test_titles).collect();
    anyhow::ensure!(
        !all.is_empty(),
        "no paths given and none configured (see victory.example.toml)"
    );
    Ok(all)
}
