//! Lightweight Optical Flow frame generation (`VICTORY_OFG_X=2|3|4|6`; off by
//! default): frames between the title's, made by our own compute shaders, on
//! a D3D12 device with suitable typed texture formats, independently of DLSS
//! Frame Generation.
//!
//! Ported from betterVIctory-Nvidia (mazenelnahal11/bettervictory-nvidia,
//! `crates/victory-gpu/src/mfg.rs`, commit a6b7368, GPL-3.0 like this
//! project; see THIRD_PARTY.md): its three passes,
//!   1. `luma`: box-filtered luminance of the previous and the newest frame,
//!      at a fraction of the size;
//!   2. `flow`: block matching from one to the other, coarse then fine, with
//!      sub-pixel refinement in both directions and an unchanged-pixel test;
//!   3. `warp`: both frames moved along the flow to time `t` and blended, with
//!      confidence, consistency and color checks that keep the newest pixel on rejection.
//! What differs here:
//! - **Pacing.** Upstream presents its frames back to back, a millisecond
//!   or so apart, then the real one: at 20 frames a second that is two
//!   presents every 50 ms, a doubled counter but no smoother motion. Here the
//!   first frame between is shown at the title's present and the others, and
//!   then the real frame, by a thread of ours at even shares of the measured
//!   interval between the title's frames ([`pacer`]); the title's thread
//!   never sleeps for them (`VICTORY_OFG_PACING=burst`: upstream's way).
//!   The real frame is shown that much later: half a frame at 2x, as with
//!   any interpolation.
//! - **The interface plane.** With the console's two planes (the picture and
//!   the interface over it, `crate::compose`) only the picture is moved; each
//!   frame shown is composed with the interface of the title's newest frame,
//!   copied when it came (upstream locks unchanged pixels instead, kept here
//!   for a title that shows one plane).
//! - **Cost.** The flow's resolution, search radius and block size come from
//!   a preset (`VICTORY_OFG_PRESET`, `VICTORY_OFG_SCALE`): about 49 million
//!   texture reads a 1080p frame for Performance, 490 million for Balanced,
//!   855 million for Quality.
//! - **Measured.** GPU timestamps around the passes, read back some frames
//!   later (no wait); the F3 panel and the log say real and shown frames a
//!   second, the passes' GPU time per real frame and the memory they take.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use crate::host::{Host, transition};

/// The multiplier asked for at the start (`VICTORY_OFG_X`): 0 off, else 2, 3,
/// 4 or 6 frames shown for each one rendered.
pub(crate) fn multiplier() -> u32 {
    static X: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *X.get_or_init(|| {
        parse_multiplier(std::env::var("VICTORY_OFG_X").ok().as_deref()).unwrap_or_else(|| {
            tracing::warn!("VICTORY_OFG_X expects 0, 2, 3, 4 or 6; optical flow disabled");
            0
        })
    })
}

fn parse_multiplier(value: Option<&str>) -> Option<u32> {
    match value.unwrap_or("0").trim().parse().ok()? {
        0 | 1 => Some(0),
        n @ (2 | 3 | 4 | 6) => Some(n),
        _ => None,
    }
}

/// Whether frames are shown at even shares of the frame's time (default), or
/// back to back as upstream did (`VICTORY_OFG_PACING=burst`).
pub(crate) fn paced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        match std::env::var("VICTORY_OFG_PACING")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "" | "even" => true,
            "burst" => false,
            _ => {
                tracing::warn!("VICTORY_OFG_PACING expects even or burst; using even");
                true
            }
        }
    })
}

/// The flow's cost: size divisor, search radius (flow texels, coarse step 2)
/// and block radius (texels each way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Preset {
    pub scale: u32,
    pub radius: u32,
    pub block: u32,
}

impl Preset {
    pub(crate) const PERFORMANCE: Preset = Preset {
        scale: 8,
        radius: 4,
        block: 1,
    };
    pub(crate) const BALANCED: Preset = Preset {
        scale: 4,
        radius: 4,
        block: 2,
    };
    pub(crate) const QUALITY: Preset = Preset {
        scale: 4,
        radius: 6,
        block: 2,
    };

    /// From `VICTORY_OFG_PRESET` (performance, balanced, quality; performance if
    /// unset) and `VICTORY_OFG_SCALE` (4 or 8: the flow's size divisor).
    fn from(preset: Option<&str>, scale: Option<&str>) -> Preset {
        let mut p = match preset.map(|p| p.trim().to_ascii_lowercase()) {
            Some(p) if p == "performance" => Preset::PERFORMANCE,
            Some(p) if p == "quality" => Preset::QUALITY,
            Some(p) if p == "balanced" => Preset::BALANCED,
            None => Preset::PERFORMANCE,
            _ => {
                tracing::warn!(
                    "VICTORY_OFG_PRESET expects performance, balanced or quality; using performance"
                );
                Preset::PERFORMANCE
            }
        };
        if let Some(s) = scale {
            match s.trim().parse::<u32>() {
                Ok(n @ (4 | 8)) => p.scale = n,
                _ => tracing::warn!("VICTORY_OFG_SCALE expects 4 or 8; using the preset's scale"),
            }
        }
        p
    }

    /// Texture reads of the flow pass for a `width` x `height` frame (each
    /// candidate a block of both frames; coarse grid, 8 fine, 4 sub-pixel).
    pub(crate) fn flow_reads(self, width: u32, height: u32) -> u64 {
        let side = u64::from(self.radius / 2) * 2 + 1;
        let candidates = side * side + 8 + 5 + 4;
        let block = u64::from(2 * self.block + 1).pow(2);
        let texels = u64::from(width.div_ceil(self.scale)) * u64::from(height.div_ceil(self.scale));
        texels * candidates * block * 4
    }
}

pub(crate) fn preset() -> Preset {
    static P: std::sync::OnceLock<Preset> = std::sync::OnceLock::new();
    *P.get_or_init(|| {
        Preset::from(
            std::env::var("VICTORY_OFG_PRESET").ok().as_deref(),
            std::env::var("VICTORY_OFG_SCALE").ok().as_deref(),
        )
    })
}

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), DescriptorTable(SRV(t0, numDescriptors=2), UAV(u0, numDescriptors=2), SRV(t2, numDescriptors=2), UAV(u2, numDescriptors=1), SRV(t4, numDescriptors=1), UAV(u3, numDescriptors=1)), StaticSampler(s0, filter=FILTER_MIN_MAG_LINEAR_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP, addressW=TEXTURE_ADDRESS_CLAMP)"

cbuffer Params : register(b0) {
    uint width;
    uint height;
    uint fw;
    uint fh;
    float t;
    uint scale;
    uint radius;
    uint block;
};

Texture2D<float4> prev_tex : register(t0);
Texture2D<float4> curr_tex : register(t1);
RWTexture2D<float> luma_prev_uav : register(u0);
RWTexture2D<float> luma_curr_uav : register(u1);
Texture2D<float> luma_prev : register(t2);
Texture2D<float> luma_curr : register(t3);
RWTexture2DArray<float4> flow_uav : register(u2);
Texture2DArray<float4> flow_tex : register(t4);
RWTexture2D<float4> out_uav : register(u3);
SamplerState linear_clamp : register(s0);

static const float3 LUMA_W = float3(0.2126, 0.7152, 0.0722);

#ifdef PASS_LUMA
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void luma_main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= fw || id.y >= fh) return;
    uint2 base = id.xy * scale;
    float sp = 0.0;
    float sc = 0.0;
    // A 4x4 sample of the scale x scale cell (all of it at scale 4).
    uint step = max(scale / 4, 1);
    [unroll]
    for (uint y = 0; y < 4; y++) {
        [unroll]
        for (uint x = 0; x < 4; x++) {
            uint2 p = min(base + uint2(x, y) * step, uint2(width - 1, height - 1));
            sp += dot(prev_tex.Load(int3(p, 0)).rgb, LUMA_W);
            sc += dot(curr_tex.Load(int3(p, 0)).rgb, LUMA_W);
        }
    }
    luma_prev_uav[id.xy] = sp * 0.0625;
    luma_curr_uav[id.xy] = sc * 0.0625;
}
#endif

#ifdef PASS_FLOW
float sample_luma(Texture2D<float> tex, int2 p) {
    return tex.Load(int3(clamp(p, int2(0, 0), int2(int(fw) - 1, int(fh) - 1)), 0));
}

float block_sad(int2 center, int2 delta, bool reverse) {
    int b = int(block);
    float sad = 0.0;
    for (int dy = -b; dy <= b; dy++) {
        for (int dx = -b; dx <= b; dx++) {
            int2 p = center + int2(dx, dy);
            float a = reverse ? sample_luma(luma_curr, p) : sample_luma(luma_prev, p);
            float c = reverse ? sample_luma(luma_prev, p + delta) : sample_luma(luma_curr, p + delta);
            sad += abs(a - c);
        }
    }
    float n = float((2 * b + 1) * (2 * b + 1));
    return sad / n;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void flow_main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= fw || id.y >= fh) return;
    int2 c = int2(id.xy);
    bool reverse = id.z != 0;
    float sad0 = block_sad(c, int2(0, 0), reverse);
    // Unchanged pixels (a still scene, a still interface): no motion.
    if (sad0 < 0.010) {
        flow_uav[id] = float4(0.0, 0.0, 1.0, 1.0);
        return;
    }
    int r = int(radius);
    // Coarse search, step 2.
    int2 best = int2(0, 0);
    float best_sad = sad0;
    for (int dy = -r; dy <= r; dy += 2) {
        for (int dx = -r; dx <= r; dx += 2) {
            if (dx == 0 && dy == 0) continue;
            float penalty = 0.0006 * (abs(dx) + abs(dy));
            float s = block_sad(c, int2(dx, dy), reverse) + penalty;
            if (s < best_sad) {
                best_sad = s;
                best = int2(dx, dy);
            }
        }
    }
    // The coarse stride can miss a one-cell translation and select a distant
    // lookalike. Check the near-zero axes before refining the best match.
    for (int k = 0; k < 4; k++) {
        int2 cand = k < 2 ? int2(2 * k - 1, 0) : int2(0, 2 * k - 5);
        float s = block_sad(c, cand, reverse) + 0.0006;
        if (s < best_sad) {
            best_sad = s;
            best = cand;
        }
    }
    // One texel round the coarse winner.
    int2 fine = best;
    for (int fy = -1; fy <= 1; fy++) {
        for (int fx = -1; fx <= 1; fx++) {
            if (fx == 0 && fy == 0) continue;
            int2 cand = best + int2(fx, fy);
            if (any(abs(cand) > r)) continue;
            float penalty = 0.0006 * (abs(cand.x) + abs(cand.y));
            float s = block_sad(c, cand, reverse) + penalty;
            if (s < best_sad) {
                best_sad = s;
                fine = cand;
            }
        }
    }
    // Parabolic sub-texel refinement along x and y.
    float sx_l = block_sad(c, fine + int2(-1, 0), reverse);
    float sx_r = block_sad(c, fine + int2(1, 0), reverse);
    float sy_u = block_sad(c, fine + int2(0, -1), reverse);
    float sy_d = block_sad(c, fine + int2(0, 1), reverse);
    float center = block_sad(c, fine, reverse);
    float denom_x = sx_l - 2.0 * center + sx_r;
    float denom_y = sy_u - 2.0 * center + sy_d;
    float sub_x = denom_x > 1e-4 ? clamp(0.5 * (sx_l - sx_r) / denom_x, -0.5, 0.5) : 0.0;
    float sub_y = denom_y > 1e-4 ? clamp(0.5 * (sy_u - sy_d) / denom_y, -0.5, 0.5) : 0.0;
    float2 v = (float2(fine) + float2(sub_x, sub_y)) * float(scale);
    float conf = saturate((1.0 - center / max(sad0, 0.001) - 0.18) * 2.0)
        * saturate(1.0 - 8.0 * center);
    if (any(abs(fine) >= r)) conf = 0.0;
    flow_uav[id] = float4(v, conf, 0.0);
}
#endif

#ifdef PASS_WARP
float4 bilinear(Texture2D<float4> tex, float2 p) {
    return tex.SampleLevel(linear_clamp, (p + 0.5) / float2(width, height), 0);
}

float4 motion_at(float2 pixel, uint direction) {
    int2 cell = clamp(int2(floor(pixel / scale)), int2(0, 0), int2(int(fw) - 1, int(fh) - 1));
    return flow_tex.Load(int4(cell, direction, 0));
}

bool inside_frame(float2 p) {
    return all(p >= 0.0) && all(p <= float2(width - 1, height - 1));
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void warp_main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) return;
    float2 pos = float2(id.xy);
    float4 newest = curr_tex.Load(int3(id.xy, 0));
    // Reverse motion is anchored in the newest image, forward in the old one.
    float4 seed = motion_at(pos, 1);
    if (seed.w > 0.5 || seed.z < 0.35) {
        out_uav[id.xy] = newest;
        return;
    }
    float2 p1 = pos - seed.xy * (1.0 - t);
    float4 backward = motion_at(p1, 1);
    float2 p0 = p1 + backward.xy;
    float4 forward = motion_at(p0, 0);
    if (min(forward.z, backward.z) < 0.35
        || length(forward.xy + backward.xy) > max(1.5, 0.30 * scale)
        || length(seed.xy - backward.xy) > max(2.0, 0.55 * scale)
        || !inside_frame(p0) || !inside_frame(p1)) {
        out_uav[id.xy] = newest;
        return;
    }
    float2 v = 0.5 * (forward.xy - backward.xy);
    p0 = pos - t * v;
    p1 = pos + (1.0 - t) * v;
    if (!inside_frame(p0) || !inside_frame(p1)) {
        out_uav[id.xy] = newest;
        return;
    }
    float4 a = bilinear(prev_tex, p0);
    float4 b = bilinear(curr_tex, p1);
    float3 diff = abs(a.rgb - b.rgb);
    out_uav[id.xy] = max(diff.r, max(diff.g, diff.b)) <= 0.10 ? lerp(a, b, t) : newest;
}
#endif
"#;

struct Pipelines {
    root: ID3D12RootSignature,
    luma: ID3D12PipelineState,
    flow: ID3D12PipelineState,
    warp: ID3D12PipelineState,
}

fn pipelines(device: &ID3D12Device) -> windows::core::Result<Pipelines> {
    let mut root: Option<ID3D12RootSignature> = None;
    let mut make = |define: &str, entry| -> windows::core::Result<ID3D12PipelineState> {
        let code =
            crate::host::compile(&format!("#define {define}\n{SOURCE}"), entry, s!("cs_5_1"))?;
        // SAFETY: compiled code with its root signature in it.
        unsafe {
            if root.is_none() {
                root = Some(device.CreateRootSignature(0, &code)?);
            }
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            };
            device.CreateComputePipelineState(&desc)
        }
    };
    let luma = make("PASS_LUMA", s!("luma_main"))?;
    let flow = make("PASS_FLOW", s!("flow_main"))?;
    let warp = make("PASS_WARP", s!("warp_main"))?;
    Ok(Pipelines {
        root: root.ok_or_else(windows::core::Error::empty)?,
        luma,
        flow,
        warp,
    })
}

fn texture(
    device: &ID3D12Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    uav: bool,
    initial: D3D12_RESOURCE_STATES,
) -> windows::core::Result<ID3D12Resource> {
    texture_layers(device, (width, height), format, uav, initial, 1)
}

fn texture_layers(
    device: &ID3D12Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    uav: bool,
    initial: D3D12_RESOURCE_STATES,
    layers: u16,
) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: layers,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
        Flags: if uav {
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        } else {
            D3D12_RESOURCE_FLAG_NONE
        },
        ..Default::default()
    };
    let mut res: Option<ID3D12Resource> = None;
    // SAFETY: a plain texture in the card's memory.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            initial,
            None,
            &mut res,
        )?
    };
    res.ok_or_else(windows::core::Error::empty)
}

/// Read by compute and pixel shaders alike, without transitions.
pub(crate) const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0,
);

/// GPU timestamps around the passes, read some lists later (no wait).
fn supports(device: &ID3D12Device, format: DXGI_FORMAT, filtered: bool) -> bool {
    let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
        Format: format,
        ..Default::default()
    };
    let mut flags = D3D12_FORMAT_SUPPORT1_TEXTURE2D.0
        | D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0
        | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0;
    if filtered {
        flags |= D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE.0;
    }
    // SAFETY: format support query with the matching structure.
    let asked = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_FORMAT_SUPPORT,
            (&raw mut support).cast(),
            size_of_val(&support) as u32,
        )
    };
    asked.is_ok()
        && support.Support1.0 & flags == flags
        && support
            .Support2
            .contains(D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE)
}

pub(crate) fn copyable(desc: &D3D12_RESOURCE_DESC) -> bool {
    desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && desc.Width > 0
        && desc.Height > 0
        && desc.MipLevels == 1
        && desc.DepthOrArraySize == 1
        && desc.SampleDesc.Count == 1
        && desc.SampleDesc.Quality == 0
}

struct Stamps {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    data: *const u64,
    /// Pairs given out so far.
    next: u64,
    /// Pairs read so far.
    read: u64,
    frequency: u64,
    pending: std::collections::VecDeque<(u64, u64)>,
}

/// Pairs in the ring.
const STAMPS: u64 = 32;

impl Stamps {
    fn new(host: &Host) -> Option<Stamps> {
        let device = &host.device;
        let mut heap: Option<ID3D12QueryHeap> = None;
        // SAFETY: plain creation.
        unsafe {
            device
                .CreateQueryHeap(
                    &D3D12_QUERY_HEAP_DESC {
                        Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                        Count: (STAMPS * 2) as u32,
                        NodeMask: 0,
                    },
                    &mut heap,
                )
                .ok()?;
        }
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: STAMPS * 2 * 8,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut back: Option<ID3D12Resource> = None;
        let mut data = std::ptr::null_mut();
        // SAFETY: a read-back buffer, mapped for good (read only where the
        // card resolved pairs long finished).
        unsafe {
            device
                .CreateCommittedResource(
                    &props,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut back,
                )
                .ok()?;
            back.as_ref()?.Map(0, None, Some(&mut data)).ok()?;
        }
        Some(Stamps {
            heap: heap?,
            back: back?,
            data: data.cast(),
            next: 0,
            read: 0,
            frequency: host.timestamp_frequency().max(1),
            pending: Default::default(),
        })
    }

    /// Records the start of a pair; returns it for [`Stamps::end`].
    fn begin(&mut self, list: &ID3D12GraphicsCommandList) -> Option<u64> {
        if self.next - self.read == STAMPS {
            return None;
        }
        let pair = self.next;
        self.next += 1;
        // SAFETY: a query of our heap.
        unsafe {
            list.EndQuery(
                &self.heap,
                D3D12_QUERY_TYPE_TIMESTAMP,
                ((pair % STAMPS) * 2) as u32,
            )
        };
        Some(pair)
    }

    fn end(&self, list: &ID3D12GraphicsCommandList, pair: u64) {
        let at = ((pair % STAMPS) * 2) as u32;
        // SAFETY: queries of our heap, resolved into our buffer.
        unsafe {
            list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, at + 1);
            list.ResolveQueryData(
                &self.heap,
                D3D12_QUERY_TYPE_TIMESTAMP,
                at,
                2,
                &self.back,
                u64::from(at) * 8,
            );
        }
    }

    /// The pairs long enough recorded, read: their GPU microseconds summed.
    fn collect(&mut self, finished: u64) -> u64 {
        let mut micros = 0;
        while self
            .pending
            .front()
            .is_some_and(|&(_, fence)| fence <= finished)
        {
            let (pair, _) = self.pending.pop_front().unwrap();
            let at = ((pair % STAMPS) * 2) as usize;
            // SAFETY: the submission containing ResolveQueryData has completed.
            let [a, b] = unsafe {
                [
                    self.data.add(at).read_volatile(),
                    self.data.add(at + 1).read_volatile(),
                ]
            };
            if b > a {
                micros += (b - a) * 1_000_000 / self.frequency;
            }
            self.read = pair + 1;
        }
        micros
    }
}

/// Since the last line: real frames given, frames made between, GPU
/// microseconds of the passes; and the bytes of card memory taken.
static STATS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
pub(crate) const LOCK: usize = 0;
pub(crate) const RECORD: usize = 1;
pub(crate) const SUBMIT: usize = 2;
pub(crate) const PRESENT: usize = 3;
pub(crate) const FENCE_AGE: usize = 4;
pub(crate) const PLAIN_PRESENT: usize = 5;
pub(crate) const STALE: usize = 0;
pub(crate) const FENCE_BUSY: usize = 1;
pub(crate) const QUEUE_BUSY: usize = 2;
pub(crate) const BUFFER_BUSY: usize = 3;
pub(crate) const CONTENDED: usize = 4;
static TIMING: [(AtomicU64, AtomicU64, AtomicU64); 6] =
    [const { (AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)) }; 6];
static DROPS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static LAST_COUNTS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

pub(crate) fn observe(kind: usize, elapsed: std::time::Duration) {
    let (count, total, max) = &TIMING[kind];
    let micros = elapsed.as_micros() as u64;
    count.fetch_add(1, Relaxed);
    total.fetch_add(micros, Relaxed);
    max.fetch_max(micros, Relaxed);
}

pub(crate) fn drop_reason(kind: usize) {
    DROPS[kind].fetch_add(1, Relaxed);
}

pub(crate) fn panel_drops() -> Option<String> {
    (multiplier() >= 2).then(|| {
        let made = LAST_COUNTS[0].load(Relaxed);
        let dropped = LAST_COUNTS[1].load(Relaxed);
        format!("OFG ACCEPTED {made}  SKIPPED {dropped}")
    })
}

static BYTES: AtomicU64 = AtomicU64::new(0);
/// Frames shown for each one rendered, for the frame-rate texts (1: off).
static PER: AtomicU32 = AtomicU32::new(1);
/// Of the last frame-rate line, for the panel: GPU ms a real frame, MB.
static PANEL: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// For the frame-rate texts: frames shown for each one rendered (1 while off).
pub(crate) fn shown_per_frame() -> u32 {
    PER.load(Relaxed).max(1)
}

/// The panel's line, while it is on.
pub(crate) fn panel_line() -> Option<String> {
    (multiplier() >= 2).then(|| {
        let ms = f64::from(PANEL[0].load(Relaxed)) / 100.0;
        let mb = PANEL[1].load(Relaxed);
        format!("OPTICAL FLOW {}X  GPU {ms:.2} MS  {mb} MB", multiplier())
    })
}

/// With the frame-rate line: what it did per real frame over `frames`.
pub(crate) fn line(frames: f64) {
    if multiplier() < 2 || frames <= 0.0 {
        return;
    }
    let real = STATS[0].swap(0, Relaxed) as f64;
    let made = STATS[1].swap(0, Relaxed) as f64;
    let micros = STATS[2].swap(0, Relaxed) as f64;
    let per_real = micros / frames / 1000.0;
    let mb = BYTES.load(Relaxed) >> 20;
    PANEL[0].store((per_real * 100.0) as u32, Relaxed);
    PANEL[1].store(mb as u32, Relaxed);
    let drops = DROPS.each_ref().map(|n| n.swap(0, Relaxed));
    LAST_COUNTS[0].store(made as u32, Relaxed);
    LAST_COUNTS[1].store(drops.iter().sum::<u64>() as u32, Relaxed);
    if ofg_trace() {
        let stats = TIMING.each_ref().map(|(count, total, max)| {
            let count = count.swap(0, Relaxed).max(1);
            (
                total.swap(0, Relaxed) as f64 / count as f64 / 1000.0,
                max.swap(0, Relaxed) as f64 / 1000.0,
            )
        });
        eprintln!(
            "OFG timing ({}, {} real): full GPU {:.2} ms/real; CPU mean/max ms lock {:?}, record {:?}, submit {:?}, present {:?}, fence age upper bound {:?}, fallback present {:?}; accepted {:.0}, skips stale/fence/queue/buffer/lock {:?}",
            if paced() { "even" } else { "burst" },
            frames,
            micros / frames / 1000.0,
            stats[LOCK],
            stats[RECORD],
            stats[SUBMIT],
            stats[PRESENT],
            stats[FENCE_AGE],
            stats[PLAIN_PRESENT],
            made,
            drops
        );
    } else {
        for (count, total, max) in &TIMING {
            count.store(0, Relaxed);
            total.store(0, Relaxed);
            max.store(0, Relaxed);
        }
    }
    let p = preset();
    tracing::info!(
        "Lightweight Optical Flow (VICTORY_OFG_X={}, flow at 1/{} size, search {} texels, blocks {}x{}, {} pacing): per frame \
         {:.2} real frames given, {:.2} made between, GPU {per_real:.2} ms a real frame (timestamps), {mb} MB of card memory",
        multiplier(),
        p.scale,
        p.radius,
        2 * p.block + 1,
        2 * p.block + 1,
        if paced() { "even" } else { "burst" },
        real / frames,
        made / frames,
    );
}

fn ofg_trace() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var("VICTORY_OFG_TRACE").is_ok_and(|v| v.trim() == "1"))
}

/// The generator of one presenter: two frames of history, the newest frame's
/// interface plane, the flow and the frame made.
pub(crate) struct Ofg {
    pipes: Pipelines,
    heap: ID3D12DescriptorHeap,
    step: u64,
    pub(crate) size: (u32, u32),
    flow_size: (u32, u32),
    pub(crate) format: DXGI_FORMAT,
    history: [ID3D12Resource; 2],
    /// `history[curr]` is the newest real frame.
    curr: usize,
    has_prev: bool,
    /// The flow is readable (made for the newest frame, not let go yet).
    flowed: bool,
    /// The interface plane of the newest frame (two-plane presents).
    overlay: Option<(ID3D12Resource, DXGI_FORMAT, (u32, u32))>,
    luma: [ID3D12Resource; 2],
    flow: ID3D12Resource,
    pub(crate) out: ID3D12Resource,
    stamps: Option<Stamps>,
    recorded_stamps: std::ops::Range<u64>,
    /// When the last real frame came, and the interval between them (ms).
    last: Option<std::time::Instant>,
    interval_ms: f64,
}

// SAFETY: used under the presenter's lock; D3D12 objects are free-threaded and
// `Stamps::data` is a mapping only read there.
unsafe impl Send for Ofg {}

impl Ofg {
    /// For frames of `size` in `format` (the typed format of the picture), with
    /// an interface plane in `overlay` if the title shows two.
    pub(crate) fn new(
        host: &Host,
        size: (u32, u32),
        format: DXGI_FORMAT,
        overlay: Option<(DXGI_FORMAT, (u32, u32))>,
    ) -> windows::core::Result<Ofg> {
        let device = &host.device;
        if !supports(device, format, true)
            || !supports(device, DXGI_FORMAT_R16_FLOAT, false)
            || !supports(device, DXGI_FORMAT_R16G16B16A16_FLOAT, false)
        {
            return Err(windows::core::Error::new(
                windows::Win32::Foundation::E_NOTIMPL,
                "optical flow texture formats need shader reads and typed UAV stores",
            ));
        }
        let pipes = pipelines(device)?;
        let p = preset();
        let flow_size = (
            size.0.div_ceil(p.scale).max(1),
            size.1.div_ceil(p.scale).max(1),
        );
        let history = [
            texture(device, size, format, false, READ)?,
            texture(device, size, format, false, READ)?,
        ];
        let luma = [
            texture(
                device,
                flow_size,
                DXGI_FORMAT_R16_FLOAT,
                true,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )?,
            texture(
                device,
                flow_size,
                DXGI_FORMAT_R16_FLOAT,
                true,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )?,
        ];
        let flow = texture_layers(
            device,
            flow_size,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            true,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            2,
        )?;
        let out = texture(
            device,
            size,
            format,
            true,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )?;
        let overlay = match overlay {
            Some((f, at)) => Some((texture(device, at, f, false, READ)?, f, at)),
            None => None,
        };
        // Two tables of nine (newest frame in history 0 or 1).
        // SAFETY: plain creation and descriptors of live resources in it.
        let (heap, step) = unsafe {
            let heap: ID3D12DescriptorHeap =
                device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 18,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })?;
            let step = device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                as usize;
            let cpu0 = heap.GetCPUDescriptorHandleForHeapStart();
            let at = |slot: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: cpu0.ptr + slot * step,
            };
            let srv = |fmt: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: fmt,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            let uav = |fmt: DXGI_FORMAT| D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: fmt,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            };
            let flow_srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                        MipLevels: 1,
                        ArraySize: 2,
                        ..Default::default()
                    },
                },
            };
            let flow_uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_UAV {
                        ArraySize: 2,
                        ..Default::default()
                    },
                },
            };
            for set in 0..2usize {
                let base = set * 9;
                device.CreateShaderResourceView(&history[1 - set], Some(&srv(format)), at(base));
                device.CreateShaderResourceView(&history[set], Some(&srv(format)), at(base + 1));
                device.CreateUnorderedAccessView(
                    &luma[0],
                    None,
                    Some(&uav(DXGI_FORMAT_R16_FLOAT)),
                    at(base + 2),
                );
                device.CreateUnorderedAccessView(
                    &luma[1],
                    None,
                    Some(&uav(DXGI_FORMAT_R16_FLOAT)),
                    at(base + 3),
                );
                device.CreateShaderResourceView(
                    &luma[0],
                    Some(&srv(DXGI_FORMAT_R16_FLOAT)),
                    at(base + 4),
                );
                device.CreateShaderResourceView(
                    &luma[1],
                    Some(&srv(DXGI_FORMAT_R16_FLOAT)),
                    at(base + 5),
                );
                device.CreateUnorderedAccessView(&flow, None, Some(&flow_uav), at(base + 6));
                device.CreateShaderResourceView(&flow, Some(&flow_srv), at(base + 7));
                device.CreateUnorderedAccessView(&out, None, Some(&uav(format)), at(base + 8));
            }
            (heap, step as u64)
        };
        let pixel = |f: DXGI_FORMAT| {
            if f == DXGI_FORMAT_R16G16B16A16_FLOAT {
                8u64
            } else {
                4
            }
        };
        let full = u64::from(size.0) * u64::from(size.1);
        let small = u64::from(flow_size.0) * u64::from(flow_size.1);
        let bytes = full * pixel(format) * 3
            + overlay
                .as_ref()
                .map_or(0, |o| u64::from(o.2.0) * u64::from(o.2.1) * pixel(o.1))
            + small * (2 * 2 + 16);
        BYTES.store(bytes, Relaxed);
        tracing::info!(
            width = size.0,
            height = size.1,
            flow_width = flow_size.0,
            flow_height = flow_size.1,
            format = format.0,
            interface_plane = overlay.is_some(),
            mb = bytes >> 20,
            flow_reads_millions = p.flow_reads(size.0, size.1) / 1_000_000,
            x = multiplier(),
            "Lightweight Optical Flow frame generation ready"
        );
        Ok(Ofg {
            pipes,
            heap,
            step,
            size,
            flow_size,
            format,
            history,
            curr: 0,
            has_prev: false,
            flowed: false,
            overlay,
            luma,
            flow,
            out,
            stamps: Stamps::new(host),
            recorded_stamps: 0..0,
            last: None,
            interval_ms: 50.0,
        })
    }

    pub(crate) fn matches(
        &self,
        size: (u32, u32),
        format: DXGI_FORMAT,
        overlay: Option<(DXGI_FORMAT, (u32, u32))>,
    ) -> bool {
        self.size == size
            && self.format == format
            && self.overlay.as_ref().map(|o| (o.1, o.2)) == overlay
    }

    /// The interface snapshot and its format (two-plane presents), in [`READ`].
    pub(crate) fn interface(&self) -> Option<(&ID3D12Resource, DXGI_FORMAT)> {
        self.overlay.as_ref().map(|o| (&o.0, o.1))
    }

    pub(crate) fn interface_size(&self) -> Option<(u32, u32)> {
        self.overlay.as_ref().map(|o| o.2)
    }

    /// Discard history on a plain present or after a large timing gap.
    pub(crate) fn reset_history(&mut self) {
        self.has_prev = false;
        self.last = None;
    }

    pub(crate) fn submitted(&mut self, flight: u64, finished: u64) {
        if let Some(stamps) = &mut self.stamps {
            for pair in self.recorded_stamps.clone() {
                stamps.pending.push_back((pair, flight));
            }
            self.recorded_stamps = stamps.next..stamps.next;
            STATS[2].fetch_add(stamps.collect(finished), Relaxed);
        }
    }

    /// The newest real frame (in [`READ`]).
    pub(crate) fn newest(&self) -> &ID3D12Resource {
        &self.history[self.curr]
    }

    /// The interval between the title's frames, measured (ms).
    pub(crate) fn interval_ms(&self) -> f64 {
        self.interval_ms
    }

    /// A real frame came: `picture` (and `interface`, if two planes) in
    /// `COPY_SOURCE` go into history, and with a frame before it, the flow
    /// between them is made. Returns whether frames between can be made now.
    pub(crate) fn ingest(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        picture: &ID3D12Resource,
        interface: Option<&ID3D12Resource>,
        now: std::time::Instant,
    ) -> bool {
        if let Some(last) = self.last.replace(now) {
            let ms = now.duration_since(last).as_secs_f64() * 1000.0;
            if (4.0..250.0).contains(&ms) {
                self.interval_ms = self.interval_ms * 0.8 + ms * 0.2;
            } else if ms > 250.0 {
                self.has_prev = false;
            }
        }
        STATS[0].fetch_add(1, Relaxed);
        self.curr = 1 - self.curr;
        let curr = &self.history[self.curr];
        // SAFETY: our resources and the caller's, in the states said.
        unsafe {
            let mut pre = vec![transition(curr, READ, D3D12_RESOURCE_STATE_COPY_DEST)];
            if let (Some((snap, ..)), Some(_)) = (&self.overlay, interface) {
                pre.push(transition(snap, READ, D3D12_RESOURCE_STATE_COPY_DEST));
            }
            list.ResourceBarrier(&pre);
            list.CopyResource(curr, picture);
            if let (Some((snap, ..)), Some(interface)) = (&self.overlay, interface) {
                list.CopyResource(snap, interface);
            }
            let mut post = vec![transition(curr, D3D12_RESOURCE_STATE_COPY_DEST, READ)];
            if let (Some((snap, ..)), Some(_)) = (&self.overlay, interface) {
                post.push(transition(snap, D3D12_RESOURCE_STATE_COPY_DEST, READ));
            }
            list.ResourceBarrier(&post);
        }
        // (A flow not let go yet: the jobs of the frame before were dropped.)
        self.flow_done(list);
        let flowed = if self.has_prev {
            self.flow(list);
            self.flowed = true;
            true
        } else {
            self.has_prev = true;
            false
        };
        flowed
    }

    fn bind(&self, list: &ID3D12GraphicsCommandList, t: f32) {
        let p = preset();
        // SAFETY: our heap and root signature, alive with us.
        unsafe {
            let gpu0 = self.heap.GetGPUDescriptorHandleForHeapStart();
            let table = D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: gpu0.ptr + (self.curr as u64) * 9 * self.step,
            };
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&self.pipes.root);
            let words: [u32; 8] = [
                self.size.0,
                self.size.1,
                self.flow_size.0,
                self.flow_size.1,
                t.to_bits(),
                p.scale,
                p.radius,
                p.block,
            ];
            list.SetComputeRoot32BitConstants(0, 8, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, table);
        }
    }

    /// Luma and flow; leaves the flow readable and the lumas writable.
    fn flow(&self, list: &ID3D12GraphicsCommandList) {
        let groups = |n: u32| n.div_ceil(8);
        // SAFETY: our pipelines and resources, in the states said.
        unsafe {
            self.bind(list, 0.5);
            list.SetPipelineState(&self.pipes.luma);
            list.Dispatch(groups(self.flow_size.0), groups(self.flow_size.1), 1);
            list.ResourceBarrier(&[
                transition(
                    &self.luma[0],
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                ),
                transition(
                    &self.luma[1],
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                ),
            ]);
            list.SetPipelineState(&self.pipes.flow);
            list.Dispatch(groups(self.flow_size.0), groups(self.flow_size.1), 2);
            list.ResourceBarrier(&[
                transition(
                    &self.luma[0],
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                ),
                transition(
                    &self.luma[1],
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                ),
                transition(
                    &self.flow,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                ),
            ]);
        }
    }

    /// The frame at time `t` (0 previous, 1 newest) into `out`, which is left
    /// in [`READ`] (for the composer or a copy: [`Ofg::out_done`] after).
    pub(crate) fn warp(&mut self, list: &ID3D12GraphicsCommandList, t: f32) {
        // SAFETY: the flow is readable (after `flow`), `out` writable.
        unsafe {
            self.bind(list, t);
            list.SetPipelineState(&self.pipes.warp);
            list.Dispatch(self.size.0.div_ceil(8), self.size.1.div_ceil(8), 1);
            list.ResourceBarrier(&[transition(
                &self.out,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                READ,
            )]);
        }
    }

    pub(crate) fn begin_pass(&mut self, list: &ID3D12GraphicsCommandList) -> Option<u64> {
        self.stamps.as_mut().and_then(|s| s.begin(list))
    }

    pub(crate) fn end_pass(&mut self, list: &ID3D12GraphicsCommandList, pair: Option<u64>) {
        if let (Some(stamps), Some(pair)) = (&self.stamps, pair) {
            stamps.end(list, pair);
            self.recorded_stamps.end = pair + 1;
        }
    }

    /// `out` writable again, after what read it.
    pub(crate) fn out_done(&self, list: &ID3D12GraphicsCommandList) {
        // SAFETY: left in `READ` by `warp`.
        unsafe {
            list.ResourceBarrier(&[transition(
                &self.out,
                READ,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )])
        };
    }

    /// The flow writable again, once the frames between of this real frame
    /// are made.
    pub(crate) fn flow_done(&mut self, list: &ID3D12GraphicsCommandList) {
        if !std::mem::take(&mut self.flowed) {
            return;
        }
        // SAFETY: left readable by `flow`.
        unsafe {
            list.ResourceBarrier(&[transition(
                &self.flow,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )])
        };
    }

    pub(crate) fn report_generated() {
        STATS[1].fetch_add(1, Relaxed);
        PER.store(multiplier(), Relaxed);
    }

    pub(crate) fn report_inactive() {
        PER.store(1, Relaxed);
    }
}

/// One present the pacer makes: a frame between at `t`, or the real one
/// (`t` 1), when it is due.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Job {
    pub at: std::time::Instant,
    pub expires: std::time::Instant,
    pub generation: u64,
    pub t: f32,
    /// The last of its real frame: the flow is let go after it.
    pub last: bool,
}

/// Presents due in order. The presenter lock serializes the worker and the
/// title, which can advance an outstanding real frame if the next one arrives.
static JOBS: std::sync::Mutex<std::collections::VecDeque<Job>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
static MORE: std::sync::Condvar = std::sync::Condvar::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// True between a generated present and the accepted real frame that follows it.
static REAL_PENDING: AtomicBool = AtomicBool::new(false);

pub(crate) fn real_presented() {
    REAL_PENDING.store(false, Relaxed);
}

struct DeadlineClock {
    wake: OwnedHandle,
    timer: OwnedHandle,
}

impl DeadlineClock {
    fn new() -> Option<Self> {
        use windows::Win32::System::Threading::*;
        // SAFETY: newly created handles, each owned by the returned clock.
        unsafe {
            let wake = OwnedHandle::from_raw_handle(CreateEventW(None, false, false, None).ok()?.0);
            let timer = OwnedHandle::from_raw_handle(
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
                .ok()?
                .0,
            );
            Some(Self { wake, timer })
        }
    }

    fn wait(&self, duration: Option<std::time::Duration>) -> bool {
        use windows::Win32::Foundation::{HANDLE, WAIT_FAILED};
        use windows::Win32::System::Threading::*;
        let wake = HANDLE(self.wake.as_raw_handle());
        // SAFETY: both handles remain owned by the clock. Negative timer
        // values are relative to now, in 100 ns units.
        unsafe {
            if let Some(duration) = duration {
                let timer = HANDLE(self.timer.as_raw_handle());
                let due = -((duration.as_nanos().div_ceil(100)).max(1) as i64);
                SetWaitableTimer(timer, &due, 0, None, None, false).is_ok()
                    && WaitForMultipleObjects(&[wake, timer], false, INFINITE) != WAIT_FAILED
            } else {
                WaitForSingleObject(wake, INFINITE) != WAIT_FAILED
            }
        }
    }
}

static DEADLINE_CLOCK: std::sync::OnceLock<Option<DeadlineClock>> = std::sync::OnceLock::new();

fn wake_pacer() {
    if let Some(Some(clock)) = DEADLINE_CLOCK.get() {
        // SAFETY: the clock holds the event for the life of the pacer.
        let _ = unsafe {
            windows::Win32::System::Threading::SetEvent(windows::Win32::Foundation::HANDLE(
                clock.wake.as_raw_handle(),
            ))
        };
    }
    MORE.notify_one();
}

/// The presents of a real frame that came at `now`, with the frame between at
/// `1/n` shown already: the others at even shares of `interval_ms`
/// (`paced`), or a millisecond apart (burst), and the real frame last.
pub(crate) fn schedule(now: std::time::Instant, n: u32, interval_ms: f64) {
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    *jobs = scheduled_jobs(now, n, interval_ms, paced(), generation());
    REAL_PENDING.store(true, Relaxed);
    drop(jobs);
    wake_pacer();
}

fn scheduled_jobs(
    now: std::time::Instant,
    n: u32,
    interval_ms: f64,
    even: bool,
    generation: u64,
) -> std::collections::VecDeque<Job> {
    let grace = (interval_ms / f64::from(n) * 0.45).clamp(4.0, 12.0);
    offsets(n, interval_ms, even)
        .into_iter()
        .map(|(ms, t, last)| {
            let at = now + std::time::Duration::from_secs_f64(ms / 1000.0);
            Job {
                at,
                expires: at + std::time::Duration::from_secs_f64(grace / 1000.0),
                t,
                last,
                generation,
            }
        })
        .collect()
}

/// The presents after the first frame between, for `n` frames shown per real
/// frame `interval_ms` apart: (ms after the real frame came, `t`, the last).
fn offsets(n: u32, interval_ms: f64, paced: bool) -> Vec<(f64, f32, bool)> {
    let share = if paced {
        interval_ms / f64::from(n)
    } else {
        1.0
    };
    (2..=n)
        .map(|k| {
            (
                share * f64::from(k - 1),
                if k == n { 1.0 } else { k as f32 / n as f32 },
                k == n,
            )
        })
        .collect()
}

pub(crate) fn generation() -> u64 {
    GENERATION.load(Relaxed)
}

pub(crate) fn discard_jobs() -> bool {
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    GENERATION.fetch_add(1, Relaxed);
    let pending = REAL_PENDING.swap(false, Relaxed) || !jobs.is_empty();
    jobs.clear();
    drop(jobs);
    wake_pacer();
    pending
}

pub(crate) fn take_due() -> Option<Job> {
    let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    while jobs.front().is_some_and(|job| now > job.expires) {
        jobs.pop_front();
        drop_reason(STALE);
    }
    if jobs.front().is_some_and(|job| job.at <= now) {
        jobs.pop_front()
    } else {
        None
    }
}

pub(crate) fn start_pacer() -> bool {
    static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STARTED.get_or_init(|| {
        match std::thread::Builder::new()
            .name("victory-ofg-pacer".into())
            .spawn(|| {
                let mut clock = DEADLINE_CLOCK.get_or_init(DeadlineClock::new).as_ref();
                loop {
                    let jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
                    let wait = jobs
                        .front()
                        .map(|job| job.at.saturating_duration_since(std::time::Instant::now()));
                    if !wait.is_some_and(|wait| wait.is_zero()) {
                        if let Some(high_resolution) = clock {
                            drop(jobs);
                            if !high_resolution.wait(wait) {
                                clock = None;
                            }
                        } else if let Some(wait) = wait {
                            drop(
                                MORE.wait_timeout(jobs, wait)
                                    .unwrap_or_else(|e| e.into_inner()),
                            );
                        } else {
                            drop(MORE.wait(jobs).unwrap_or_else(|e| e.into_inner()));
                        }
                        continue;
                    }
                    drop(jobs);
                    if let Some(host) = crate::host::host() {
                        host.present_ofg_due();
                    } else {
                        discard_jobs();
                    }
                }
            }) {
            Ok(_) => true,
            Err(error) => {
                tracing::warn!(%error, "optical flow pacer could not start");
                false
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_their_costs() {
        assert_eq!(parse_multiplier(None), Some(0));
        assert_eq!(parse_multiplier(Some(" 2 ")), Some(2));
        assert_eq!(parse_multiplier(Some("100")), None);
        assert_eq!(Preset::from(None, None), Preset::PERFORMANCE);
        assert_eq!(Preset::from(Some("Performance"), None), Preset::PERFORMANCE);
        assert_eq!(
            Preset::from(Some("quality"), Some("8")),
            Preset {
                scale: 8,
                ..Preset::QUALITY
            }
        );
        assert_eq!(
            Preset::from(Some("balanced"), Some("5")),
            Preset::BALANCED,
            "only 4 or 8"
        );
        // 1080p: the two-way Quality search costs much more than Performance.
        let q = Preset::QUALITY.flow_reads(1920, 1080);
        let p = Preset::PERFORMANCE.flow_reads(1920, 1080);
        assert!((820_000_000..910_000_000).contains(&q), "{q}");
        assert!(p * 15 < q, "{p} {q}");
    }

    #[cfg(feature = "diagnostics")]
    fn synthetic_target(host: &Host, size: (u32, u32)) -> ID3D12Resource {
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: test textures with explicit render-target states.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES {
                        Type: D3D12_HEAP_TYPE_DEFAULT,
                        ..Default::default()
                    },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                        Width: u64::from(size.0),
                        Height: size.1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        Format: format,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                        ..Default::default()
                    },
                    target,
                    None,
                    &mut resource,
                )
                .unwrap();
        }
        resource.unwrap()
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn backend_interpolates_and_composes_newest_hud() {
        use crate::compose::Composer;
        use windows::Win32::Foundation::RECT;

        let host = crate::host::host().expect("D3D12 adapter");
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let size = (32, 24);
        let mut ofg =
            Ofg::new(host, size, format, Some((format, size))).expect("RGBA8 OFG backend");
        let mut compositor = Composer::new(host, format).unwrap();
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let source = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let make = || synthetic_target(host, size);
        let (prev, curr, hud, output) = (make(), make(), make(), make());
        let work = host.new_list().unwrap();
        let list = &work.list;
        // SAFETY: test textures stay alive until the synchronous submission completes.
        unsafe {
            list.ClearRenderTargetView(host.rtv(Some(&prev), None), &[0.25, 0.0, 0.0, 1.0], None);
            list.ClearRenderTargetView(host.rtv(Some(&curr), None), &[0.375, 0.0, 0.0, 1.0], None);
            let rtv = host.rtv(Some(&hud), None);
            list.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 0.0], None);
            list.ResourceBarrier(&[
                transition(&prev, target, source),
                transition(&curr, target, source),
                transition(&hud, target, source),
            ]);
            let stamp = ofg.begin_pass(list);
            let now = std::time::Instant::now();
            assert!(!ofg.ingest(list, &prev, Some(&hud), now));
            list.ResourceBarrier(&[transition(&hud, source, target)]);
            list.ClearRenderTargetView(
                rtv,
                &[0.0, 0.5, 0.0, 0.5],
                Some(&[RECT {
                    left: 1,
                    top: 0,
                    right: 2,
                    bottom: size.1 as i32,
                }]),
            );
            list.ResourceBarrier(&[transition(&hud, target, source)]);
            assert!(ofg.ingest(
                list,
                &curr,
                Some(&hud),
                now + std::time::Duration::from_millis(40)
            ));
            ofg.warp(list, 0.5);
            compositor
                .record(
                    host,
                    0,
                    list,
                    [(&ofg.out, format), ofg.interface().unwrap()],
                    &output,
                    size,
                )
                .unwrap();
            ofg.out_done(list);
            ofg.flow_done(list);
            list.ResourceBarrier(&[transition(&output, target, source)]);
            let (buffer, footprint) =
                crate::capture::read_back(&host.device, list, &output).unwrap();
            ofg.end_pass(list, stamp);
            work.close();
            host.execute(&[&work]);
            ofg.submitted(0, 0);
            host.device.GetDeviceRemovedReason().unwrap();
            let mut mapped = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut mapped)).unwrap();
            let first = mapped.cast::<u8>().add(footprint.Offset as usize);
            let pixels: [u8; 8] = std::slice::from_raw_parts(first, 8).try_into().unwrap();
            buffer.Unmap(0, None);
            for (actual, expected) in pixels.iter().zip([96, 0, 0, 255, 48, 128, 0, 255]) {
                assert!(
                    actual.abs_diff(expected) <= 1,
                    "unexpected OFG pixels: {pixels:?}"
                );
            }
            if let Some(stamps) = &ofg.stamps {
                assert!(stamps.pending.is_empty());
                assert_eq!(stamps.read, 1);
            }
            eprintln!("D3D12 optical-flow and newest HUD readback: {pixels:?}");
        }
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn moving_texture_is_warped_in_the_correct_direction() {
        use windows::Win32::Foundation::RECT;

        let host = crate::host::host().expect("D3D12 adapter");
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let size = (96, 32);
        let mut ofg = Ofg::new(host, size, format, None).unwrap();
        let old = synthetic_target(host, size);
        let new = synthetic_target(host, size);
        let work = host.new_list().unwrap();
        let list = &work.list;
        let scale = preset().scale as i32;
        let values = [
            0.0, 0.2, 0.6, 0.4, 0.9, 0.1, 0.73, 0.32, 0.5, 0.89, 0.2, 0.68,
        ];
        let source = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let now = std::time::Instant::now();

        // SAFETY: test resources remain live through synchronous readback.
        unsafe {
            for (tex, offset) in [(&old, 0), (&new, scale)] {
                let rtv = host.rtv(Some(tex), None);
                list.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0], None);
                for (i, &v) in values.iter().enumerate() {
                    let left = i as i32 * scale + offset;
                    if left >= size.0 as i32 {
                        break;
                    }
                    let rect = RECT {
                        left,
                        top: 0,
                        right: (left + scale).min(size.0 as i32),
                        bottom: size.1 as i32,
                    };
                    list.ClearRenderTargetView(rtv, &[v, v, v, 1.0], Some(&[rect]));
                }
                list.ResourceBarrier(&[transition(tex, target, source)]);
            }
            assert!(!ofg.ingest(list, &old, None, now));
            assert!(ofg.ingest(list, &new, None, now + std::time::Duration::from_millis(40)));
            ofg.warp(list, 0.5);
            list.ResourceBarrier(&[transition(&ofg.out, READ, source)]);
            let (buffer, footprint) =
                crate::capture::read_back(&host.device, list, &ofg.out).unwrap();
            work.close();
            host.execute(&[&work]);
            host.device.GetDeviceRemovedReason().unwrap();
            let mut mapped = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut mapped)).unwrap();
            let row = mapped.cast::<u8>().add(footprint.Offset as usize);
            let pixels = std::slice::from_raw_parts(row, size.0 as usize * 4);
            // The midpoint at the last pixel of cell 5 should contain old
            // cell 5 (0.1). The unwarped new frame there contains cell 4 (0.9).
            let x = (6 * scale - 1) as usize;
            let value = pixels[4 * x];
            buffer.Unmap(0, None);
            assert!(value.abs_diff(26) <= 8, "midpoint at {x}: red={value}");
        }
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    #[ignore = "opens a synthetic DXGI window; run separately for Off, Even and Burst"]
    fn sustained_presenter_smoke() {
        let host = crate::host::host().expect("D3D12 adapter");
        let size = (640, 360);
        let source = synthetic_target(host, size);
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let work = host.new_list().unwrap();
        work.close();
        let n = 550;
        let interval = std::time::Duration::from_millis(40);
        let start = std::time::Instant::now();
        let mut worst = std::time::Duration::ZERO;
        for frame in 0..n {
            let due = start + interval * frame;
            std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
            work.reset();
            // SAFETY: one synchronous write, then the presenter reads it
            // on the same queue. The texture outlives both command lists.
            unsafe {
                let colour = (frame % 64) as f32 / 64.0;
                work.list.ClearRenderTargetView(
                    host.rtv(Some(&source), None),
                    &[colour, 0.2, 0.1, 1.0],
                    None,
                );
            }
            work.close();
            host.execute(&[&work]);
            let begin = std::time::Instant::now();
            assert!(
                host.present_planes(&source, target.0 as u32, None, u64::from(frame))
                    .is_some()
            );
            let time = begin.elapsed();
            if frame >= 30 {
                worst = worst.max(time);
            }
        }
        host.drop_presenter();
        // SAFETY: query of the live test device.
        unsafe { host.device.GetDeviceRemovedReason().unwrap() };
        eprintln!(
            "synthetic present: {n} real frames in {:.2}s, worst call after warmup {:.2}ms",
            start.elapsed().as_secs_f64(),
            worst.as_secs_f64() * 1000.0
        );
    }

    #[test]
    fn a_missed_real_followup_forces_the_next_real_frame() {
        discard_jobs();
        for accepted in [false, true] {
            schedule(std::time::Instant::now(), 2, 40.0);
            // Simulate a worker which consumed the job. An empty queue alone
            // must never be mistaken for a successful real present.
            let job = JOBS.lock().unwrap().pop_front().unwrap();
            assert!(job.last);
            if accepted {
                real_presented();
            }
            assert_eq!(discard_jobs(), !accepted);
        }
    }

    #[test]
    fn pacing_batches_are_bounded_and_expire() {
        let at = std::time::Instant::now();
        for even in [true, false] {
            let batch = scheduled_jobs(at, 6, 50.0, even, 7);
            assert_eq!(batch.len(), 5);
            assert!(
                batch
                    .iter()
                    .all(|job| job.generation == 7 && job.at < job.expires)
            );
            assert!(batch.back().unwrap().last);
            let jobs = scheduled_jobs(at, 2, 50.0, even, 8);
            assert_eq!(jobs.len(), 1);
            assert!(jobs[0].last);
            assert_eq!(
                jobs[0].at.duration_since(at).as_millis(),
                if even { 25 } else { 1 }
            );
        }
    }

    /// 2x at 20 frames a second: the real frame half a frame after the one
    /// between; 4x: quarters; burst: a millisecond apart (upstream).
    #[test]
    fn presents_come_at_even_shares_of_the_frame() {
        assert_eq!(offsets(2, 50.0, true), [(25.0, 1.0, true)]);
        assert_eq!(
            offsets(4, 60.0, true),
            [(15.0, 0.5, false), (30.0, 0.75, false), (45.0, 1.0, true)]
        );
        assert_eq!(
            offsets(3, 60.0, false),
            [(1.0, 2.0 / 3.0, false), (2.0, 1.0, true)]
        );
        assert_eq!(offsets(6, 60.0, true).len(), 5);
    }
}
