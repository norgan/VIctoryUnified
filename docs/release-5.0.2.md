# VIctoryUnified 5.0.2

**Lightweight Optical Flow** is an experimental frame generation mode. It is off
by default. The revised presenter checks DXGI capacity and uses one
fence-tracked slot for optional frame generation. It drops work that misses
its deadline. The shader tests forward and reverse motion for agreement and
keeps the newest unwarped pixel where motion is unreliable.

Optical Flow can run with NVIDIA DLSS upscaling. GPU readback and synthetic
presenter tests passed, but gameplay performance and smoothness vary. A
same-route gameplay run has yet to establish 90% real FPS retention. See
[Optical Flow](optical-flow.md) for diagnostics and testing.

The release launcher installs its companion runtime and the optional setup
scripts into the user's VIctoryUnified profile. Keep both EXEs together.
Shader warming uses six workers. BCPack titles require a compatible
[local table file](asset-policy.md#bcpack-format-tables).
