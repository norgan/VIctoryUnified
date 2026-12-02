# Game settings

The launcher's **Game Options** page holds every game setting. The in-game F1 menu is gone (4.0.0): F1 does nothing; F3 still shows and hides the stats panel and F4 opens the optional trainer.

## How it works

- The page has a control for each variable below, by category (the bottom ones start folded), and under them the **Environment Variables** editor: one `NAME=value` a line, `#` for comments.
- Both show the same text, the launcher's single configuration. Changing a control rewrites only that variable's line; typing in the editor updates the controls at once. There is no Apply button.
- Removing a line gives that setting back to the game's own default (the "Not set" column).
- Lines without a control are passed to the game as they are typed. Unknown variables, variables this build does not read, the old F1 menu's variables, duplicates and experimental switches are flagged under the editor. Invalid values are errors and PLAY waits until they are fixed.
- Buttons: Copy All Variables, Paste Configuration (each pasted variable replaces or adds its line), Import, Export, Reset to Defaults, Undo. Profiles save and load whole configurations. Everything is saved automatically in `launcher-settings.toml` in the install folder.
- The Play page's presets (Max performance, Balanced, Quality) set only render scale, descriptor sync and thread counts in the same configuration.

## What the game gets

PLAY starts the game with exactly that configuration, each name once (the last line wins). Nothing else is added or kept from elsewhere:

- no hidden launch defaults: the defaults are visible lines of the configuration (Reset to Defaults restores them);
- `VICTORY_*` variables in the launcher's own environment are not passed on;
- the game does not read the old F1 menu's `victory.env` when the launcher starts it.

The launcher only adds its own folders (`VICTORY_GAME_DIR`, `VICTORY_CACHE_DIR`, `VICTORY_DATA_DIR`), the PC FSR DLL path when one is installed in the `fsr` folder, and OptiScaler's own variables when OptiScaler is chosen. Settings apply when the game starts: press Play again after changing them. Settings that change shader translation re-translate the shaders at the next start (6 workers).

Notes on how the game reads some variables:

- A DLSS quality (`VICTORY_DLSS_MODE`) alone turns native DLSS on; `VICTORY_DLSS=0` turns it off.
- A frame-generation multiplier (`VICTORY_FRAMEGEN_X`) alone turns DLSS Frame Generation on; `VICTORY_FRAMEGEN=0` turns it off. It needs native DLSS (or a PC FSR DLL) as the upscaler for its depth and motion vectors.
- `VICTORY_NO_WATCHDOG` is on whenever it is set, even to 0.

Started without the launcher (`victory.exe run ... --execute`), the game still reads `victory.env` (`VICTORY_MENU_FILE`, or `data/victory.env`) and the environment. `victory.exe config` prints the resolved configuration without starting the game.

## Variables

### Graphics and rendering

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_CONSOLE` | Console profile | `series-s`, `series-x` | Series S | Which Xbox the game runs as. Series S renders less and is faster. |
| `VICTORY_RENDER_SCALE` | Render scale | number 0.2 to 1.0 | the game's own 2/3 | Share of the output size the 3D scene is drawn at before upscaling (0.5: 960x540 for 1080p). Lower is faster and softer. |
| `VICTORY_OWN_UPSCALER` | Game's own upscaler instead of FSR | 1 on, 0 off | FSR when available | The game's built-in upscaling pass in place of AMD FSR. Used when no PC FSR DLL is installed. |
| `VICTORY_F16_NEAREST` | 16-bit float rounding fix | 1 on, 0 off | off | Rounds half-precision maths as the console does. Fixes picture errors. |
| `VICTORY_WAVE64_PAIRED` | Paired wave64 shaders | 1 on, 0 off | off | Translates the console's 64-wide shader programs in pairs. Fixes missing effects. |
| `VICTORY_E5_TARGETS` | Packed HDR render targets | `r11g11b10` | 16-bit float | Stand-in format for the console's shared-exponent targets. r11g11b10 uses less memory. |
| `VICTORY_TEXTURE_DROP_LEVELS` | Texture quality | `0`, `1`, `2` | Full | Leaves the largest levels of big textures out (never below 256 px): each step is a quarter of their video memory, reading and uploading. Softer surfaces up close; fewer stalls on 8 GB cards. Needs Texture levels on demand off (the default). (experimental) |

### DLSS and upscaling

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_DLSS` | Native DLSS upscaling | 1 on, 0 off | off | NVIDIA DLSS (through Streamline) does the game's upscaling. RTX cards. |
| `VICTORY_DLSS_MODE` | DLSS quality | `ultraperformance`, `performance`, `balanced`, `quality`, `dlaa` | Quality | How much smaller the scene is drawn. Performance is fastest; DLAA draws at full size. |
| `VICTORY_DLSS_PRESET` | DLSS model | `default`, `e`, `f`, `j`, `k`, `l`, `m` | Default | Which DLSS model (preset). Default lets the driver choose. |
| `VICTORY_FSR_DLL` | PC FSR DLL path | text | the install's fsr folder, if it has the DLL | A PC AMD FidelityFX upscaler DLL for the game's FSR. Without one the game's own upscaler is used. |

### Frame Generation

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_FRAMEGEN` | DLSS Frame Generation | 1 on, 0 off | off | Generated frames between rendered ones (RTX 40/50). Adds latency. |
| `VICTORY_FRAMEGEN_X` | Frames shown per frame rendered | `2`, `3`, `4`, `5`, `6`, `0` | 2x | 2x on RTX 40; 3x-6x need RTX 50. 0 keeps it ready but off (there is no in-game menu to turn it on now). |
| `VICTORY_MENU_FG_TYPE` | Frame generation type | `auto`, `dlss`, `fsr` | Auto | fsr turns DLSS Frame Generation off (FSR frame generation comes through OptiScaler). |

### Display and resolution

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_FRAME_INTERVAL_MS` | Frame-rate cap | number 0.0 to 1000.0 | the game's own 30 fps | Milliseconds per frame (16.667 = 60 fps, 33.333 = 30, 8.333 = 120, 1 = no cap). |
| `VICTORY_VSYNC` | VSync | 1 on, 0 off | off | Waits for the display's refresh: no tearing, a little more latency. |
| `VICTORY_FULLSCREEN` | Borderless fullscreen | 1 on, 0 off | off | The game window covers the screen without borders. |
| `VICTORY_FPS_LINE` | FPS counter | 1 on, 0 off | on | Frames per second in the top-left corner. |
| `VICTORY_PANEL` | Stats panel at start | 1 on, 0 off | off | The performance panel shown from the start. F3 shows and hides it in game. |
| `VICTORY_MENU_X_RES` | Series X picture | `1440`, `1080to1440`, `4k` | the game's own | Output size with the Series X profile. |

### Controls

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_MOUSE_CAPTURE` | Mouse capture | 1 on, 0 off | off | On: the mouse steers the camera and stays in the window. Off: the mouse is yours. |
| `VICTORY_MNK` | Mouse and keyboard | 1 on, 0 off | on | Keyboard and mouse play as a controller (keys in bindings.ini). |
| `VICTORY_IME_ENGLISH` | English keyboard layout | 1 on, 0 off | off | Switches the keyboard to English while the game has focus. |

### Lighting and visual effects

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_AMBIENT` | Light estimate | number 0.05 to 4.0 | off | Stand-in for the light the console's ray-traced probes give. Fixes dark rooms. |
| `VICTORY_AMBIENT_AIR` | Fog cap | number 0.0 to 10.0 | the game's own | Most light the fog scatters, as a multiple of the light around. Stops glowing slabs of fog. |

### Skip effects (more FPS, worse picture)

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_SKIP_SHADOWS` | No shadows | 1 on, 0 off | drawn | Skips drawing the scene into the sun's and lights' shadow maps (the scene is drawn several extra times for them). Nothing casts shadows. (experimental) |
| `VICTORY_SKIP_VEGETATION` | No foliage | 1 on, 0 off | drawn | Skips foliage, bushes and tree leaves. Big savings in green areas; the world looks bare. (experimental) |
| `VICTORY_SKIP_DISTANT` | Short draw distance | 1 on, 0 off | drawn | Skips the distant stand-ins (super-LOD models, impostors, far lights): the world ends where detailed objects end. (experimental) |
| `VICTORY_SKIP_REFLECTIONS` | No planar reflections | 1 on, 0 off | drawn | Skips redrawing the scene for mirror and water reflections. (experimental) |
| `VICTORY_SKIP_VOLUMETRICS` | No volumetric light and fog | 1 on, 0 off | drawn | Skips light shafts and fog volumes, with the passes that combine them into the picture. (experimental) |
| `VICTORY_SKIP_PARTICLES` | No particles | 1 on, 0 off | drawn | Skips GPU particles and rain/weather particles. (experimental) |
| `VICTORY_SKIP_DECALS` | No decals | 1 on, 0 off | drawn | Skips decals (dirt, markings, blood, tyre tracks) drawn onto surfaces. (experimental) |

### Game world

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_SCRIPTHOOK` | ScriptHook VI (F4 trainer) | 1 on, 0 off | off | Starts a locally installed ScriptHook VI: the F4 trainer and plugins such as the densities below. Offline Story Mode only. (experimental) |
| `VICTORY_SCRIPTHOOK_DIR` | ScriptHook VI folder | text | scripthook beside the install's bin folder | The folder holding shvi\shvi_core.dll. |
| `VICTORY_WORLD_PED_DENSITY` | Pedestrian density | number 0.0 to 1.0 | the game's own | Share of people on foot the game spawns (1.0: the game's own). Fewer people, fewer draw calls. Needs the F4 trainer setup. (experimental) |
| `VICTORY_WORLD_TRAFFIC_DENSITY` | Traffic density | number 0.0 to 1.0 | the game's own | Share of moving cars the game spawns (1.0: the game's own). Needs the F4 trainer setup. (experimental) |
| `VICTORY_WORLD_PARKED_DENSITY` | Parked car density | number 0.0 to 1.0 | the game's own | Share of parked cars the game spawns (1.0: the game's own). Needs the F4 trainer setup. (experimental) |
| `VICTORY_WORLD_PED_DISTANCE` | People draw distance (m) | whole number 10 to 2000 | the game's own | People farther than this are not drawn. Lower: fewer draw calls, people pop in closer. You and mission characters are left alone. Needs the F4 trainer setup. (experimental) |
| `VICTORY_WORLD_VEHICLE_DISTANCE` | Vehicle draw distance (m) | whole number 10 to 2000 | the game's own | Vehicles farther than this are not drawn. Your vehicle and mission vehicles are left alone. Needs the F4 trainer setup. (experimental) |
| `VICTORY_WORLD_VEHICLE_LOD` | Vehicle detail | number 0.1 to 1.0 | the game's own | Vehicles switch to their simpler models sooner (1.0: the game's own, 0.1: soonest). Your vehicle is left alone. Needs the F4 trainer setup. (experimental) |

### Performance optimizations

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_THIN` | Thin lists | 1 on, 0 off | off | Records the game's draw calls on worker threads. Faster on most CPUs; heads may be missing on some. |
| `VICTORY_THIN_THREADS` | Draw-call threads | whole number 1 to 32 | 8 | Threads for thin lists. 6 measured best here; more is not faster. |
| `VICTORY_LAND_THREADS` | Landing threads | whole number 1 to 16 | automatic | Threads that land the game's data on the card. |
| `VICTORY_MAP_THREADS` | Memory-mapping threads | text | 8 | Threads that map the game's streamed pages (or auto). |
| `VICTORY_JOIN_PARTS` | Join parts | whole number 1 to 64 | 1 | Submissions joined into one. Fewer, bigger submissions. |
| `VICTORY_JOIN_COPIES` | Join copies | 1 on, 0 off | off | Joins small copies into one. |
| `VICTORY_RELAY` | Relay | `0`, `1`, `2` | 2 | Hands buffer copies to a relay thread. 2: fastest; 0: off (fixes stretched triangles on some PCs). |
| `VICTORY_RELAY_COPY` | Relay copies | 1 on, 0 off | off | The relay also does the copies' landing. |
| `VICTORY_INDIRECT_BATCH` | Indirect batch | `0`, `1`, `2` | 1 | Batches the game's indirect draws. |
| `VICTORY_INDIRECT_WINDOW` | Indirect window | 1 on, 0 off | off | Reads indirect arguments in a window. |

### CPU and GPU synchronization

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_SYNC_IN_PLACE` | Descriptor sync: compare in place | 1 on, 0 off | off | About 1% faster in the open world. No change to the picture. |
| `VICTORY_SYNC_FINE` | Descriptor sync: smaller jobs | 1 on, 0 off | off | About 1% faster in the open world. No change to the picture. |
| `VICTORY_NOTE_SKIP` | Descriptor sync: fewer locks | 1 on, 0 off | on | Descriptor writes that have nothing to take out of the texture queue or the texture spans skip those two locks (most writes in the open world). Same result. Off: every write takes both, as before. |
| `VICTORY_NULL_COPY` | Descriptor sync: copied null views | 1 on, 0 off | on | Empty descriptor slots get a null view copied from one made once, instead of a new one made each time (most of what the heap sync makes in the open world). Same descriptors. Off: made each time, as before. |
| `VICTORY_ASYNC_SUBMIT` | Async submit | 1 on, 0 off | off | Submits on its own thread. Needed by DLSS Frame Generation without thin lists. |
| `VICTORY_CARD_STEPS` | Card steps | `0`, `1`, `2` | 0 | Compares the game's buffers on the card instead of the CPU. |
| `VICTORY_CARD_AWAKE` | Keep the card awake | `1`, `turns`, `0` | off | Stops the GPU clocking down between submissions. |
| `VICTORY_CARD_REHASH_RUNS` | Card rehash runs | 1 on, 0 off | off | Rehashes changed runs of buffers on the card. |
| `VICTORY_SHOW_AFTER` | Show after | 1 on, 0 off | off | Descriptor updates shown after the frame that made them. |
| `VICTORY_WIDE_BACK` | Wide copy-backs | 1 on, 0 off | on | Copies data back to the game in wide runs. |

### Memory management

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_CARD_BUFFERS_MB` | Card buffer budget (MB) | whole number 0 to 16384 | from the card's budget | Most video memory for buffers compared on the card. Lower if VRAM runs out. |
| `VICTORY_CARD_BUFFERS_MIN_KB` | Card compares from (KB) | whole number 1 to 1048576 | the build's own minimum | Smallest buffer compared on the card. |
| `VICTORY_WINDOWS_BAR_MB` | Resizable BAR window (MB) | whole number 0 to 16384 | 0 (off) | Video memory the CPU writes straight into (needs Resizable BAR). |
| `VICTORY_PORT_CONSTANTS` | Constants heap in place | 1 on, 0 off | off | Keeps the game's constants heap where it is. (experimental) |
| `VICTORY_PC_MEMORY` | PC-native memory (experimental) | 1 on, 0 off | off | Step 1: records which copies of the game's memory only the CPU writes, only the GPU writes, or both (a log line with the frame rate). Step 2: buffers shaders cannot write, which were read by the card from the PC's memory at every use, are kept in video memory the CPU writes through Resizable BAR. Needs Resizable BAR; without it step 2 does nothing. See docs/pc-memory.md. (experimental) |
| `VICTORY_PC_MEMORY_BAR_MB` | PC-native memory: video memory for step 2 (MB) | whole number 0 to 4096 | 2048 | Most video memory step 2 takes for buffers the CPU writes through Resizable BAR. 0 turns step 2 off and keeps step 1. Lower it if video memory runs out; a fifth of the card's budget is always left free. (experimental) |
| `VICTORY_PC_MEMORY_BAR_FIRST` | PC-native memory: step 2b | 1 on, 0 off | on (with PC-native memory) | Buffers shaders cannot write, and that the game's own copies have not written, go to video memory the CPU writes before a card copy is made: no copy in the PC's memory, no per-submission sends, no copy work on the card. Off: only buffers that would not get a card copy (step 2). For comparing the two. (experimental) |
| `VICTORY_PC_MEMORY_BAR_COPIED` | PC-native memory: step 2c | 1 on, 0 off | on (with step 2b) | Buffers the game fills with its own copies (uploads) go to video memory the CPU writes too: most of the CPU-only data. The game's copies into them run on the card in order. Off: only buffers no game copy wrote (step 2b). (experimental) |
| `VICTORY_AGILITY` | Direct3D 12 Agility SDK | `1`, `0` | Windows 10 only | Newer Direct3D 12 runtime beside the game. Windows 11 has it built in. |

### Texture streaming

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_TEXTURE_NO_WAIT` | Texture no wait | 1 on, 0 off | off | Does not wait for textures still uploading. Fewer stalls; a texture can show late. |
| `VICTORY_UPLOAD_AHEAD` | Upload ahead | 1 on, 0 off | off | Uploads streamed textures before they are drawn. |
| `VICTORY_LEVELS_ON_DEMAND` | Texture levels on demand | 1 on, 0 off | off | Uploads texture levels only when drawn. (experimental) |
| `VICTORY_TEXBACK_ASYNC` | Texture read-backs on their own thread | 1 on, 0 off | off | Texture copies back to the game off the main thread. (experimental) |

### Advanced and experimental

| Variable | Setting | Values | Not set | What it does |
| --- | --- | --- | --- | --- |
| `VICTORY_BVH_BUILDER` | Ray tracing | 1 on, 0 off | off | Builds the ray-tracing structures. Very slow and partly broken; use with Render scale unset. (experimental) |
| `VICTORY_BVH_SIZES_WAIT` | Ray tracing: wait for sizes | 1 on, 0 off | off | Waits for structure sizes (with ray tracing). (experimental) |
| `VICTORY_NO_WATCHDOG` | No watchdog | any value on; remove the line for off | off | Stops the game ending itself when a frame takes very long (any value turns it on). (experimental) |
| `VICTORY_PARAM_DUMP` | Dump the game's parameter table | 1 on, 0 off | off | Writes every render parameter (hash and value) to params-60s.txt and params-180s.txt in the data folder. For finding LOD and distance settings. (experimental) |
| `VICTORY_PARAMS` | Parameter overrides | text | none | 0xHASH=value pairs, comma separated (a value with a dot is a float, else a whole number): those game parameters are set and kept at those values. (experimental) |
| `VICTORY_DESC_SPLIT` | Descriptor timing in the log | 1 on, 0 off | off | Logs where the making of descriptors goes each frame (stale-view notes, views and twins, nulls, putting, keeping). A little overhead; for finding what to speed up next. (experimental) |
| `VICTORY_LOG` | Log filter | text | info | What the log keeps: warn, info, debug, or per module (victory_gpu=info,warn). |
### Not read by this build

`VICTORY_AMBIENT_SPECULAR`, `VICTORY_WATER_LIGHT`, `VICTORY_LEAVE_OUT`, `VICTORY_EARLY_DEPTH`, `VICTORY_WC_NO_BACK`, `VICTORY_SOFT_VIEWS` and `VICTORY_QUALITY` were in the F1 menu or older launchers but have no effect in this build. `VICTORY_WORLD_OBJECT_DISTANCE` (prop draw distance) was tried and removed: making a script handle for every prop crashes the game.

### Other switches

- `VICTORY_STREAMLINE_DIR` points to a local NVIDIA Streamline runtime; the launcher fetches Streamline from NVIDIA when native DLSS or DLSS Frame Generation is chosen.
- `VICTORY_STREAMLINE_PRESENT=1` requests the Streamline swap-chain proxy for upscaling alone. `VICTORY_REFLEX_SLEEP=1` enables optional Reflex sleep. `VICTORY_FRAMEGEN_HUDLESS=0` disables the separate HUD-less colour copy. `VICTORY_FRAMEGEN_FOCUSED_ONLY=1` generates frames only while the game has focus.
- `VICTORY_MNK_BINDINGS` points to the mouse-and-keyboard bindings file (Game Options, Controls: Edit key bindings).
- `VICTORY_SCRIPTHOOK=1` opts into an installed ScriptHook VI host. See [ScriptHook host setup](scripthook-host.md).
