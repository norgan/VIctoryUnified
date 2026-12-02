//! The game's `VICTORY_*` variables the Game Options page has controls for: names,
//! types, what the game does when one is not set, and the values it accepts, as the
//! runtime reads them (each entry names where). Variables not listed here are passed
//! to the game as they are typed.

/// What a setting mainly changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    Performance,
    Quality,
    Stability,
}

impl Impact {
    pub fn name(self) -> &'static str {
        match self {
            Impact::Performance => "performance",
            Impact::Quality => "quality",
            Impact::Stability => "stability",
        }
    }
}

/// How the game reads an on/off switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// On only for `1`.
    One,
    /// On when set to anything but `0`; off when not set.
    NotZero,
    /// On unless set to `0` (on when not set).
    UnlessZero,
    /// On whenever it is set, whatever the value (off only when not set).
    Present,
}

impl On {
    pub fn is_on(self, value: Option<&str>) -> bool {
        let v = value.map(str::trim);
        match self {
            On::One => v == Some("1"),
            On::NotZero => v.is_some_and(|v| v != "0"),
            On::UnlessZero => v != Some("0"),
            On::Present => v.is_some(),
        }
    }
    /// The value written for off (`None`: the line is removed).
    pub fn off(self) -> Option<&'static str> {
        match self {
            On::Present => None,
            _ => Some("0"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Switch(On),
    /// One of these values (value, label); anything else is invalid.
    Choice(&'static [(&'static str, &'static str)]),
    /// A whole number in this range.
    Int { min: i64, max: i64 },
    /// A number in this range.
    Float { min: f64, max: f64 },
    /// Free text (a path, a filter).
    Text,
}

/// The categories, in the page's order; the last ones start folded.
pub const CATEGORIES: &[(&str, bool)] = &[
    ("Graphics and rendering", true),
    ("DLSS and upscaling", true),
    ("Frame Generation", true),
    ("Display and resolution", true),
    ("Controls", true),
    ("Lighting and visual effects", true),
    ("Skip effects (more FPS, worse picture)", true),
    ("Game world", true),
    ("Performance optimizations", false),
    ("CPU and GPU synchronization", false),
    ("Memory management", false),
    ("Texture streaming", false),
    ("Advanced and experimental", false),
];

pub struct Var {
    pub name: &'static str,
    pub category: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub impact: &'static [Impact],
    pub kind: Kind,
    /// What the game does without it.
    pub unset: &'static str,
    pub experimental: bool,
    /// Translated shaders depend on it: run "Translate every shader again" after a change.
    pub shaders: bool,
}

use Impact::{Performance as P, Quality as Q, Stability as S};

const STAGES: &[(&str, &str)] = &[("0", "0 (off)"), ("1", "1"), ("2", "2")];

#[rustfmt::skip]
pub const VARS: &[Var] = &[
    // Graphics and rendering
    Var { name: "VICTORY_CONSOLE", category: "Graphics and rendering", label: "Console profile", help: "Which Xbox the game runs as. Series S renders less and is faster.", impact: &[P, Q], kind: Kind::Choice(&[("series-s", "Series S"), ("series-x", "Series X")]), unset: "Series S", experimental: false, shaders: false },
    Var { name: "VICTORY_RENDER_SCALE", category: "Graphics and rendering", label: "Render scale", help: "Share of the output size the 3D scene is drawn at before upscaling (0.5: 960x540 for 1080p). Lower is faster and softer.", impact: &[P, Q], kind: Kind::Float { min: 0.2, max: 1.0 }, unset: "the game's own 2/3", experimental: false, shaders: false },
    Var { name: "VICTORY_OWN_UPSCALER", category: "Graphics and rendering", label: "Game's own upscaler instead of FSR", help: "The game's built-in upscaling pass in place of AMD FSR. Used when no PC FSR DLL is installed.", impact: &[Q, S], kind: Kind::Switch(On::NotZero), unset: "FSR when available", experimental: false, shaders: false },
    Var { name: "VICTORY_F16_NEAREST", category: "Graphics and rendering", label: "16-bit float rounding fix", help: "Rounds half-precision maths as the console does. Fixes picture errors.", impact: &[Q], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: true },
    Var { name: "VICTORY_WAVE64_PAIRED", category: "Graphics and rendering", label: "Paired wave64 shaders", help: "Translates the console's 64-wide shader programs in pairs. Fixes missing effects.", impact: &[Q], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: true },
    Var { name: "VICTORY_E5_TARGETS", category: "Graphics and rendering", label: "Packed HDR render targets", help: "Stand-in format for the console's shared-exponent targets. r11g11b10 uses less memory.", impact: &[P, Q], kind: Kind::Choice(&[("r11g11b10", "r11g11b10")]), unset: "16-bit float", experimental: false, shaders: false },
    Var { name: "VICTORY_TEXTURE_DROP_LEVELS", category: "Graphics and rendering", label: "Texture quality", help: "Leaves the largest levels of big textures out (never below 256 px): each step is a quarter of their video memory, reading and uploading. Softer surfaces up close; fewer stalls on 8 GB cards. Needs Texture levels on demand off (the default).", impact: &[P, Q], kind: Kind::Choice(&[("0", "Full"), ("1", "Half (1/4 the memory)"), ("2", "Quarter (1/16 the memory)")]), unset: "Full", experimental: true, shaders: false },
    // DLSS and upscaling
    Var { name: "VICTORY_DLSS", category: "DLSS and upscaling", label: "Native DLSS upscaling", help: "NVIDIA DLSS (through Streamline) does the game's upscaling. RTX cards.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_DLSS_MODE", category: "DLSS and upscaling", label: "DLSS quality", help: "How much smaller the scene is drawn. Performance is fastest; DLAA draws at full size.", impact: &[P, Q], kind: Kind::Choice(&[("ultraperformance", "Ultra Performance"), ("performance", "Performance"), ("balanced", "Balanced"), ("quality", "Quality"), ("dlaa", "DLAA")]), unset: "Quality", experimental: false, shaders: false },
    Var { name: "VICTORY_DLSS_PRESET", category: "DLSS and upscaling", label: "DLSS model", help: "Which DLSS model (preset). Default lets the driver choose.", impact: &[Q], kind: Kind::Choice(&[("default", "Default"), ("e", "E"), ("f", "F"), ("j", "J"), ("k", "K"), ("l", "L"), ("m", "M")]), unset: "Default", experimental: false, shaders: false },
    Var { name: "VICTORY_FSR_DLL", category: "DLSS and upscaling", label: "PC FSR DLL path", help: "A PC AMD FidelityFX upscaler DLL for the game's FSR. Without one the game's own upscaler is used.", impact: &[Q], kind: Kind::Text, unset: "the install's fsr folder, if it has the DLL", experimental: false, shaders: false },
    // Frame Generation
    Var { name: "VICTORY_OFG_X", category: "Frame Generation", label: "Optical flow multiplier", help: "2x is the lightweight starting point. Higher multipliers add more GPU work and display latency.", impact: &[P], kind: Kind::Choice(&[("2", "2x"), ("3", "3x"), ("4", "4x"), ("6", "6x"), ("0", "Off"), ("1", "Off (alias)")]), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_OFG_PRESET", category: "Frame Generation", label: "Optical flow preset", help: "Performance reduces the flow resolution and search cost.", impact: &[P], kind: Kind::Choice(&[("performance", "Performance"), ("balanced", "Balanced"), ("quality", "Quality")]), unset: "Performance", experimental: true, shaders: false },
    Var { name: "VICTORY_OFG_SCALE", category: "Frame Generation", label: "Optical flow grid divisor", help: "Override the preset's motion grid resolution without changing the game's render resolution.", impact: &[P], kind: Kind::Choice(&[("8", "1/8 size"), ("4", "1/4 size")]), unset: "Preset default", experimental: true, shaders: false },
    Var { name: "VICTORY_OFG_PACING", category: "Frame Generation", label: "Optical flow pacing", help: "Even uses the pacing thread's measured deadlines. Burst is for testing.", impact: &[P], kind: Kind::Choice(&[("even", "Even"), ("burst", "Burst")]), unset: "Even", experimental: true, shaders: false },
    Var { name: "VICTORY_OFG_TRACE", category: "Frame Generation", label: "Log optical flow diagnostics", help: "Logs per-second GPU work, CPU and present timing, fence age and reasons optional work was skipped.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_FRAMEGEN", category: "Frame Generation", label: "DLSS Frame Generation", help: "Generated frames between rendered ones (RTX 40/50). Adds latency.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_FRAMEGEN_X", category: "Frame Generation", label: "Frames shown per frame rendered", help: "2x on RTX 40; 3x-6x need RTX 50. 0 keeps it ready but off (there is no in-game menu to turn it on now).", impact: &[P], kind: Kind::Choice(&[("2", "2x"), ("3", "3x"), ("4", "4x"), ("5", "5x"), ("6", "6x"), ("0", "0 (off)")]), unset: "2x", experimental: false, shaders: false },
    Var { name: "VICTORY_MENU_FG_TYPE", category: "Frame Generation", label: "Frame generation type", help: "fsr turns DLSS Frame Generation off (FSR frame generation comes through OptiScaler).", impact: &[P], kind: Kind::Choice(&[("auto", "Auto"), ("dlss", "DLSS"), ("fsr", "FSR (OptiScaler)")]), unset: "Auto", experimental: false, shaders: false },
    // Display and resolution
    Var { name: "VICTORY_FRAME_INTERVAL_MS", category: "Display and resolution", label: "Frame-rate cap", help: "Milliseconds per frame (16.667 = 60 fps, 33.333 = 30, 8.333 = 120, 1 = no cap).", impact: &[P], kind: Kind::Float { min: 0.0, max: 1000.0 }, unset: "the game's own 30 fps", experimental: false, shaders: false },
    Var { name: "VICTORY_VSYNC", category: "Display and resolution", label: "VSync", help: "Waits for the display's refresh: no tearing, a little more latency.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_FULLSCREEN", category: "Display and resolution", label: "Borderless fullscreen", help: "The game window covers the screen without borders.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_FPS_LINE", category: "Display and resolution", label: "FPS counter", help: "Frames per second in the top-left corner.", impact: &[], kind: Kind::Switch(On::UnlessZero), unset: "on", experimental: false, shaders: false },
    Var { name: "VICTORY_PANEL", category: "Display and resolution", label: "Stats panel at start", help: "The performance panel shown from the start. F3 shows and hides it in game.", impact: &[], kind: Kind::Switch(On::NotZero), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_MENU_X_RES", category: "Display and resolution", label: "Series X picture", help: "Output size with the Series X profile.", impact: &[P, Q], kind: Kind::Choice(&[("1440", "2560x1440"), ("1080to1440", "1080p to 1440p"), ("4k", "3840x2160")]), unset: "the game's own", experimental: false, shaders: false },
    // Controls
    Var { name: "VICTORY_MOUSE_CAPTURE", category: "Controls", label: "Mouse capture", help: "On: the mouse steers the camera and stays in the window. Off: the mouse is yours.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_MNK", category: "Controls", label: "Mouse and keyboard", help: "Keyboard and mouse play as a controller (keys in bindings.ini).", impact: &[], kind: Kind::Switch(On::UnlessZero), unset: "on", experimental: false, shaders: false },
    Var { name: "VICTORY_IME_ENGLISH", category: "Controls", label: "English keyboard layout", help: "Switches the keyboard to English while the game has focus.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    // Lighting and visual effects
    Var { name: "VICTORY_AMBIENT", category: "Lighting and visual effects", label: "Light estimate", help: "Stand-in for the light the console's ray-traced probes give. Fixes dark rooms.", impact: &[Q], kind: Kind::Float { min: 0.05, max: 4.0 }, unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_AMBIENT_AIR", category: "Lighting and visual effects", label: "Fog cap", help: "Most light the fog scatters, as a multiple of the light around. Stops glowing slabs of fog.", impact: &[Q], kind: Kind::Float { min: 0.0, max: 10.0 }, unset: "the game's own", experimental: false, shaders: false },
    // Performance optimizations
    Var { name: "VICTORY_THIN", category: "Performance optimizations", label: "Thin lists", help: "Records the game's draw calls on worker threads. Faster on most CPUs; heads may be missing on some.", impact: &[P, S], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_THIN_THREADS", category: "Performance optimizations", label: "Draw-call threads", help: "Threads for thin lists. 6 measured best here; more is not faster.", impact: &[P], kind: Kind::Int { min: 1, max: 32 }, unset: "8", experimental: false, shaders: false },
    Var { name: "VICTORY_LAND_THREADS", category: "Performance optimizations", label: "Landing threads", help: "Threads that land the game's data on the card.", impact: &[P], kind: Kind::Int { min: 1, max: 16 }, unset: "automatic", experimental: false, shaders: false },
    Var { name: "VICTORY_MAP_THREADS", category: "Performance optimizations", label: "Memory-mapping threads", help: "Threads that map the game's streamed pages (or auto).", impact: &[P], kind: Kind::Text, unset: "8", experimental: false, shaders: false },
    Var { name: "VICTORY_JOIN_PARTS", category: "Performance optimizations", label: "Join parts", help: "Submissions joined into one. Fewer, bigger submissions.", impact: &[P], kind: Kind::Int { min: 1, max: 64 }, unset: "1", experimental: false, shaders: false },
    Var { name: "VICTORY_JOIN_COPIES", category: "Performance optimizations", label: "Join copies", help: "Joins small copies into one.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_RELAY", category: "Performance optimizations", label: "Relay", help: "Hands buffer copies to a relay thread. 2: fastest; 0: off (fixes stretched triangles on some PCs).", impact: &[P, S], kind: Kind::Choice(STAGES), unset: "2", experimental: false, shaders: false },
    Var { name: "VICTORY_RELAY_COPY", category: "Performance optimizations", label: "Relay copies", help: "The relay also does the copies' landing.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_INDIRECT_BATCH", category: "Performance optimizations", label: "Indirect batch", help: "Batches the game's indirect draws.", impact: &[P], kind: Kind::Choice(STAGES), unset: "1", experimental: false, shaders: false },
    Var { name: "VICTORY_INDIRECT_WINDOW", category: "Performance optimizations", label: "Indirect window", help: "Reads indirect arguments in a window.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    // CPU and GPU synchronization
    Var { name: "VICTORY_SYNC_IN_PLACE", category: "CPU and GPU synchronization", label: "Descriptor sync: compare in place", help: "About 1% faster in the open world. No change to the picture.", impact: &[P], kind: Kind::Switch(On::NotZero), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_SYNC_FINE", category: "CPU and GPU synchronization", label: "Descriptor sync: smaller jobs", help: "About 1% faster in the open world. No change to the picture.", impact: &[P], kind: Kind::Switch(On::NotZero), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_NOTE_SKIP", category: "CPU and GPU synchronization", label: "Descriptor sync: fewer locks", help: "Descriptor writes that have nothing to take out of the texture queue or the texture spans skip those two locks (most writes in the open world). Same result. Off: every write takes both, as before.", impact: &[P], kind: Kind::Switch(On::UnlessZero), unset: "on", experimental: false, shaders: false },
    Var { name: "VICTORY_NULL_COPY", category: "CPU and GPU synchronization", label: "Descriptor sync: copied null views", help: "Empty descriptor slots get a null view copied from one made once, instead of a new one made each time (most of what the heap sync makes in the open world). Same descriptors. Off: made each time, as before.", impact: &[P], kind: Kind::Switch(On::UnlessZero), unset: "on", experimental: false, shaders: false },
    Var { name: "VICTORY_ASYNC_SUBMIT", category: "CPU and GPU synchronization", label: "Async submit", help: "Submits on its own thread. Needed by DLSS Frame Generation without thin lists.", impact: &[P, S], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_CARD_STEPS", category: "CPU and GPU synchronization", label: "Card steps", help: "Compares the game's buffers on the card instead of the CPU.", impact: &[P], kind: Kind::Choice(STAGES), unset: "0", experimental: false, shaders: false },
    Var { name: "VICTORY_CARD_AWAKE", category: "CPU and GPU synchronization", label: "Keep the card awake", help: "Stops the GPU clocking down between submissions.", impact: &[P], kind: Kind::Choice(&[("1", "On"), ("turns", "By turns"), ("0", "Off")]), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_CARD_REHASH_RUNS", category: "CPU and GPU synchronization", label: "Card rehash runs", help: "Rehashes changed runs of buffers on the card.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_SHOW_AFTER", category: "CPU and GPU synchronization", label: "Show after", help: "Descriptor updates shown after the frame that made them.", impact: &[P, S], kind: Kind::Switch(On::NotZero), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_WIDE_BACK", category: "CPU and GPU synchronization", label: "Wide copy-backs", help: "Copies data back to the game in wide runs.", impact: &[P], kind: Kind::Switch(On::UnlessZero), unset: "on", experimental: false, shaders: false },
    // Memory management
    Var { name: "VICTORY_CARD_BUFFERS_MB", category: "Memory management", label: "Card buffer budget (MB)", help: "Most video memory for buffers compared on the card. Lower if VRAM runs out.", impact: &[P, S], kind: Kind::Int { min: 0, max: 16384 }, unset: "from the card's budget", experimental: false, shaders: false },
    Var { name: "VICTORY_CARD_BUFFERS_MIN_KB", category: "Memory management", label: "Card compares from (KB)", help: "Smallest buffer compared on the card.", impact: &[P], kind: Kind::Int { min: 1, max: 1048576 }, unset: "the build's own minimum", experimental: false, shaders: false },
    Var { name: "VICTORY_WINDOWS_BAR_MB", category: "Memory management", label: "Resizable BAR window (MB)", help: "Video memory the CPU writes straight into (needs Resizable BAR).", impact: &[P, S], kind: Kind::Int { min: 0, max: 16384 }, unset: "0 (off)", experimental: false, shaders: false },
    Var { name: "VICTORY_PORT_CONSTANTS", category: "Memory management", label: "Constants heap in place", help: "Keeps the game's constants heap where it is.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_PC_MEMORY", category: "Memory management", label: "PC-native memory (experimental)", help: "Step 1: records which copies of the game's memory only the CPU writes, only the GPU writes, or both (a log line with the frame rate). Step 2: buffers shaders cannot write, which were read by the card from the PC's memory at every use, are kept in video memory the CPU writes through Resizable BAR. Needs Resizable BAR; without it step 2 does nothing. See docs/pc-memory.md.", impact: &[P], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_PC_MEMORY_BAR_MB", category: "Memory management", label: "PC-native memory: video memory for step 2 (MB)", help: "Most video memory step 2 takes for buffers the CPU writes through Resizable BAR. 0 turns step 2 off and keeps step 1. Lower it if video memory runs out; a fifth of the card's budget is always left free.", impact: &[P], kind: Kind::Int { min: 0, max: 4096 }, unset: "2048", experimental: true, shaders: false },
    Var { name: "VICTORY_PC_MEMORY_BAR_FIRST", category: "Memory management", label: "PC-native memory: step 2b", help: "Buffers shaders cannot write, and that the game's own copies have not written, go to video memory the CPU writes before a card copy is made: no copy in the PC's memory, no per-submission sends, no copy work on the card. Off: only buffers that would not get a card copy (step 2). For comparing the two.", impact: &[P], kind: Kind::Switch(On::UnlessZero), unset: "on (with PC-native memory)", experimental: true, shaders: false },
    Var { name: "VICTORY_PC_MEMORY_BAR_COPIED", category: "Memory management", label: "PC-native memory: step 2c", help: "Buffers the game fills with its own copies (uploads) go to video memory the CPU writes too: most of the CPU-only data. The game's copies into them run on the card in order. Off: only buffers no game copy wrote (step 2b).", impact: &[P], kind: Kind::Switch(On::UnlessZero), unset: "on (with step 2b)", experimental: true, shaders: false },
    Var { name: "VICTORY_AGILITY", category: "Memory management", label: "Direct3D 12 Agility SDK", help: "Newer Direct3D 12 runtime beside the game. Windows 11 has it built in.", impact: &[S], kind: Kind::Choice(&[("1", "Always"), ("0", "Never")]), unset: "Windows 10 only", experimental: false, shaders: false },
    // Texture streaming
    Var { name: "VICTORY_TEXTURE_NO_WAIT", category: "Texture streaming", label: "Texture no wait", help: "Does not wait for textures still uploading. Fewer stalls; a texture can show late.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_UPLOAD_AHEAD", category: "Texture streaming", label: "Upload ahead", help: "Uploads streamed textures before they are drawn.", impact: &[P], kind: Kind::Switch(On::NotZero), unset: "off", experimental: false, shaders: false },
    Var { name: "VICTORY_LEVELS_ON_DEMAND", category: "Texture streaming", label: "Texture levels on demand", help: "Uploads texture levels only when drawn.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_TEXBACK_ASYNC", category: "Texture streaming", label: "Texture read-backs on their own thread", help: "Texture copies back to the game off the main thread.", impact: &[P, S], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    // Skip effects: the runtime leaves out the pipelines of these effects by their
    // shaders' names (`crates/victory-gpu/src/pipeline/make.rs` SKIPPABLE); their
    // draws are dropped before any translation work. Read at start.
    Var { name: "VICTORY_SKIP_SHADOWS", category: "Skip effects (more FPS, worse picture)", label: "No shadows", help: "Skips drawing the scene into the sun's and lights' shadow maps (the scene is drawn several extra times for them). Nothing casts shadows.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_VEGETATION", category: "Skip effects (more FPS, worse picture)", label: "No foliage", help: "Skips foliage, bushes and tree leaves. Big savings in green areas; the world looks bare.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_DISTANT", category: "Skip effects (more FPS, worse picture)", label: "Short draw distance", help: "Skips the distant stand-ins (super-LOD models, impostors, far lights): the world ends where detailed objects end.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_REFLECTIONS", category: "Skip effects (more FPS, worse picture)", label: "No planar reflections", help: "Skips redrawing the scene for mirror and water reflections.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_VOLUMETRICS", category: "Skip effects (more FPS, worse picture)", label: "No volumetric light and fog", help: "Skips light shafts and fog volumes, with the passes that combine them into the picture.", impact: &[P, Q, S], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_PARTICLES", category: "Skip effects (more FPS, worse picture)", label: "No particles", help: "Skips GPU particles and rain/weather particles.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    Var { name: "VICTORY_SKIP_DECALS", category: "Skip effects (more FPS, worse picture)", label: "No decals", help: "Skips decals (dirt, markings, blood, tyre tracks) drawn onto surfaces.", impact: &[P, Q], kind: Kind::Switch(On::One), unset: "drawn", experimental: true, shaders: false },
    // Game world: ScriptHook VI (`apps/victory/src/scripthook_host.rs`) and its plugins,
    // installed locally; none are part of releases.
    Var { name: "VICTORY_SCRIPTHOOK", category: "Game world", label: "ScriptHook VI (F4 trainer)", help: "Starts a locally installed ScriptHook VI: the F4 trainer and plugins such as the densities below. Offline Story Mode only.", impact: &[S], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_SCRIPTHOOK_DIR", category: "Game world", label: "ScriptHook VI folder", help: "The folder holding shvi\\shvi_core.dll.", impact: &[], kind: Kind::Text, unset: "scripthook beside the install's bin folder", experimental: false, shaders: false },
    // Read by the plugin victory_density (built locally): each frame it calls the
    // game's density functions with these multipliers.
    Var { name: "VICTORY_WORLD_PED_DENSITY", category: "Game world", label: "Pedestrian density", help: "Share of people on foot the game spawns (1.0: the game's own). Fewer people, fewer draw calls. Needs the F4 trainer setup.", impact: &[P], kind: Kind::Float { min: 0.0, max: 1.0 }, unset: "the game's own", experimental: true, shaders: false },
    Var { name: "VICTORY_WORLD_TRAFFIC_DENSITY", category: "Game world", label: "Traffic density", help: "Share of moving cars the game spawns (1.0: the game's own). Needs the F4 trainer setup.", impact: &[P], kind: Kind::Float { min: 0.0, max: 1.0 }, unset: "the game's own", experimental: true, shaders: false },
    Var { name: "VICTORY_WORLD_PARKED_DENSITY", category: "Game world", label: "Parked car density", help: "Share of parked cars the game spawns (1.0: the game's own). Needs the F4 trainer setup.", impact: &[P], kind: Kind::Float { min: 0.0, max: 1.0 }, unset: "the game's own", experimental: true, shaders: false },
    Var { name: "VICTORY_WORLD_PED_DISTANCE", category: "Game world", label: "People draw distance (m)", help: "People farther than this are not drawn. Lower: fewer draw calls, people pop in closer. You and mission characters are left alone. Needs the F4 trainer setup.", impact: &[P], kind: Kind::Int { min: 10, max: 2000 }, unset: "the game's own", experimental: true, shaders: false },
    Var { name: "VICTORY_WORLD_VEHICLE_DISTANCE", category: "Game world", label: "Vehicle draw distance (m)", help: "Vehicles farther than this are not drawn. Your vehicle and mission vehicles are left alone. Needs the F4 trainer setup.", impact: &[P], kind: Kind::Int { min: 10, max: 2000 }, unset: "the game's own", experimental: true, shaders: false },
    Var { name: "VICTORY_WORLD_VEHICLE_LOD", category: "Game world", label: "Vehicle detail", help: "Vehicles switch to their simpler models sooner (1.0: the game's own, 0.1: soonest). Your vehicle is left alone. Needs the F4 trainer setup.", impact: &[P], kind: Kind::Float { min: 0.1, max: 1.0 }, unset: "the game's own", experimental: true, shaders: false },
    // Advanced and experimental
    Var { name: "VICTORY_BVH_BUILDER", category: "Advanced and experimental", label: "Ray tracing", help: "Builds the ray-tracing structures. Very slow and partly broken; use with Render scale unset.", impact: &[P, Q, S], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: true },
    Var { name: "VICTORY_BVH_SIZES_WAIT", category: "Advanced and experimental", label: "Ray tracing: wait for sizes", help: "Waits for structure sizes (with ray tracing).", impact: &[S], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_NO_WATCHDOG", category: "Advanced and experimental", label: "No watchdog", help: "Stops the game ending itself when a frame takes very long (any value turns it on).", impact: &[S], kind: Kind::Switch(On::Present), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_PARAM_DUMP", category: "Advanced and experimental", label: "Dump the game's parameter table", help: "Writes every render parameter (hash and value) to params-60s.txt and params-180s.txt in the data folder. For finding LOD and distance settings.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_PARAMS", category: "Advanced and experimental", label: "Parameter overrides", help: "0xHASH=value pairs, comma separated (a value with a dot is a float, else a whole number): those game parameters are set and kept at those values.", impact: &[P, Q, S], kind: Kind::Text, unset: "none", experimental: true, shaders: false },
    Var { name: "VICTORY_DESC_SPLIT", category: "Advanced and experimental", label: "Descriptor timing in the log", help: "Logs where the making of descriptors goes each frame (stale-view notes, views and twins, nulls, putting, keeping). A little overhead; for finding what to speed up next.", impact: &[], kind: Kind::Switch(On::One), unset: "off", experimental: true, shaders: false },
    Var { name: "VICTORY_BCPACK_TABLES", category: "Advanced and experimental", label: "Local BCPack table file", help: "Only needed for titles that request BCPack decoding. Point to a compatible table file you are authorized to use.", impact: &[], kind: Kind::Text, unset: "bcpack-tables.bin in the profile's data folder", experimental: false, shaders: false },
    Var { name: "VICTORY_LOG", category: "Advanced and experimental", label: "Log filter", help: "What the log keeps: warn, info, debug, or per module (victory_gpu=info,warn).", impact: &[], kind: Kind::Text, unset: "info", experimental: false, shaders: false },
];

/// Variables the F1 menu had that this build of the game does not read.
pub const NO_EFFECT: &[&str] = &[
    "VICTORY_AMBIENT_SPECULAR", "VICTORY_WATER_LIGHT", "VICTORY_LEAVE_OUT", "VICTORY_EARLY_DEPTH",
    "VICTORY_WC_NO_BACK", "VICTORY_SOFT_VIEWS", "VICTORY_QUALITY",
    // Prop draw distance: handles for every prop crash the game (2026-11-28).
    "VICTORY_WORLD_OBJECT_DISTANCE",
];

/// The F1 menu's own variables: the game derives others from them, so with the
/// controls here they would compete. The variable to use instead.
pub const OLD_MENU: &[(&str, &str)] = &[
    ("VICTORY_MENU_DLSS", "VICTORY_DLSS and VICTORY_DLSS_MODE"),
    ("VICTORY_MENU_FRAMEGEN", "VICTORY_FRAMEGEN and VICTORY_FRAMEGEN_X"),
    ("VICTORY_MENU_FPS", "VICTORY_FRAME_INTERVAL_MS"),
    ("VICTORY_MENU_CONSOLE", "VICTORY_CONSOLE"),
    ("VICTORY_MENU_S_RES", "VICTORY_RENDER_SCALE and VICTORY_DLSS_MODE"),
    ("VICTORY_MENU_RES", "VICTORY_MENU_X_RES"),
];

/// Set by the launcher itself for each start; not to be typed.
pub const LAUNCHER_OWNED: &[&str] = &[
    "VICTORY_GAME_DIR", "VICTORY_CACHE_DIR", "VICTORY_DATA_DIR", "VICTORY_SETTINGS_MENU", "VICTORY_MENU_FILE",
    "VICTORY_LAUNCH_DEFAULTS", "VICTORY_UNIFIED_HOME", "VICTORY_RUNNER", "VICTORY_STREAMLINE_DIR",
];

/// Ignored for safety: scripted key presses (the start screens are confirmed by the player).
pub const IGNORED: &[&str] = &["VICTORY_KEYS", "VICTORY_AUTO_INPUT", "VICTORY_KEYS_FILE"];

pub fn find(name: &str) -> Option<&'static Var> {
    VARS.iter().find(|v| v.name.eq_ignore_ascii_case(name))
}

/// Whether `value` is one `var` takes; why not, if not.
pub fn check(var: &Var, value: &str) -> Result<(), String> {
    let v = value.trim();
    match var.kind {
        Kind::Switch(On::Present) | Kind::Text => Ok(()),
        Kind::Switch(_) => {
            if v == "0" || v == "1" {
                Ok(())
            } else {
                Err("expected 1 (on) or 0 (off)".into())
            }
        }
        Kind::Choice(values) => {
            if values.iter().any(|(x, _)| x.eq_ignore_ascii_case(v)) {
                Ok(())
            } else {
                Err(format!("expected one of {}", values.iter().map(|(x, _)| *x).collect::<Vec<_>>().join(", ")))
            }
        }
        Kind::Int { min, max } => match v.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(()),
            Ok(_) => Err(format!("expected a whole number from {min} to {max}")),
            Err(_) => Err(format!("expected a whole number from {min} to {max}")),
        },
        Kind::Float { min, max } => {
            let v = if var.name == "VICTORY_AMBIENT" { v.strip_prefix("constant:").unwrap_or(v) } else { v };
            match v.parse::<f64>() {
                Ok(n) if n.is_finite() && n >= min && n <= max => Ok(()),
                _ => Err(format!("expected a number from {min} to {max}")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_categories_known() {
        let mut seen = std::collections::HashSet::new();
        for v in VARS {
            assert!(seen.insert(v.name), "{} twice", v.name);
            assert!(CATEGORIES.iter().any(|(c, _)| *c == v.category), "{}", v.category);
            assert!(!NO_EFFECT.contains(&v.name) && !LAUNCHER_OWNED.contains(&v.name), "{}", v.name);
        }
    }

    #[test]
    fn values_are_checked_as_the_game_reads_them() {
        let relay = find("VICTORY_RELAY").unwrap();
        assert!(check(relay, "1").is_ok() && check(relay, "7").is_err());
        let threads = find("VICTORY_THIN_THREADS").unwrap();
        assert!(check(threads, "6").is_ok() && check(threads, "33").is_err() && check(threads, "six").is_err());
        let scale = find("VICTORY_RENDER_SCALE").unwrap();
        assert!(check(scale, "0.5").is_ok() && check(scale, "1.5").is_err());
        let ambient = find("VICTORY_AMBIENT").unwrap();
        assert!(check(ambient, "constant:0.4").is_ok());
        assert!(On::UnlessZero.is_on(None) && !On::UnlessZero.is_on(Some("0")));
        assert!(On::NotZero.is_on(Some("2")) && !On::NotZero.is_on(None));
        assert!(On::Present.is_on(Some("0")) && On::Present.off().is_none());
    }
}
