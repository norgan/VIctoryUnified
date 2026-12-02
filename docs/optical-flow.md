# Lightweight Optical Flow

In Game Options, select **Lightweight Optical Flow** under Frame Generation.
The default is **2×** with the **Performance** preset. Select **NVIDIA DLSS
(native)** for DLSS upscaling alongside optical flow. DLSS Frame Generation,
OptiScaler frame generation, and NVIDIA Smooth Motion are separate choices.

| Variable | Default | Accepted values |
| --- | --- | --- |
| `VICTORY_OFG_X` | `0` (off) | `0`, `2`, `3`, `4`, `6`; `1` is also off |
| `VICTORY_OFG_PRESET` | `performance` | `performance`, `balanced`, `quality` |
| `VICTORY_OFG_SCALE` | Preset grid divisor | `8` (1/8 size), `4` (1/4 size) |
| `VICTORY_OFG_PACING` | `even` | `even`, `burst` |

| `VICTORY_OFG_TRACE` | `0` | `1` writes one timing summary per second to the runtime log |

The Series S presenter keeps the newest HUD separate from the warped world.
Single-plane modes have a combined input. The shader accepts motion where
forward and reverse matches agree and the warped colors are close. Else it
keeps the corresponding unwarped pixel from the newest frame.

Optional presentation uses a single private, nonblocking D3D12 slot. DXGI
capacity, an available fence, and a quiet submission path are required to
admit optional work. Even uses a high-resolution timer when available. A
late job expires or is replaced by the next real frame. The regular
presenter retains its existing synchronization and copyback behavior.

The F3 GPU time covers all OFG command lists, including history and HUD
copies, luma, both directions of flow, warp, composition and panel copies.
The diagnostic log also reports CPU record/submit/Present times, presenter
lock time, the upper bound observed when polling the fence, and skip reasons.
DXGI present counts describe accepted submissions and can exceed scanout.
Burst is a diagnostic comparison. It can show fewer frames if the display
queue is already occupied.

The native DLSS upscaler receives engine depth and motion from the FidelityFX
dispatch. Those textures use render- or display-resolution coordinates, and
their current-frame lifetime is managed by the title. DLSS Frame Generation
has its own token/tag path. Passing those textures directly to OFG's pacer
could read a later frame or a resource in a different state. The OFG path uses
its fence-owned color snapshots. A motion-vector path would first need
frame-matched snapshots and validated scaling, jitter and depth conventions.

To measure real FPS retention, warm the same cache, use the same DLSS mode and
resolution, and use the same save and route for each run. Compare frame
generation Off, 2× Performance with Even, then 2× Performance with Burst,
without changing other settings between runs. Turn on **Log optical flow
diagnostics** and run each mode for several minutes. Compare real FPS and
frame-time trends, not the generated FPS label. The retention ratio is
OFG-on real FPS divided by Off real FPS. From the repository, the backend
test exercises shader compilation, interpolation, HUD composition, timestamp
completion and readback:

```powershell
cargo test --locked --jobs 6 -p victory-gpu --features diagnostics ofg::tests -- --nocapture
$env:VICTORY_D3D12_WARP = "1"
cargo test --locked --jobs 6 -p victory-gpu --features diagnostics ofg::tests -- --nocapture
Remove-Item Env:VICTORY_D3D12_WARP
```

The ignored `ofg::tests::sustained_presenter_smoke` test presents 550 synthetic
frames on a Windows desktop. Run it in separate processes with
`VICTORY_OFG_X=0`, `VICTORY_OFG_X=2 VICTORY_OFG_PACING=even`, and
`VICTORY_OFG_X=2 VICTORY_OFG_PACING=burst`. It checks the presenter and timing
path without running the game. The synthetic rate is capped at 25 FPS, so
this check cannot establish gameplay FPS retention.
