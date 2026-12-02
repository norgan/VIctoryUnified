# VIctoryUnified 5.0.0

Options that trade picture quality for frame rate, all in Game Options and the Environment Variables editor. For 4.0.0 (Game Options replacing the F1 menu, the #3/#5 crash fix, native DLSS) see [the 4.0.0 notes](release-4.0.0.md).

## New: options for more FPS (worse picture)
- **Texture quality** (Graphics and rendering, `VICTORY_TEXTURE_DROP_LEVELS`: Full, Half, Quarter). Big textures lose their largest levels, never going below 256 px. Each step takes a quarter of their video memory, reading and uploading. Surfaces get softer.
- **Skip effects**, a new category. Each switch leaves one effect's shaders out entirely, so its draws are never sent to the card:
  - shadows (`VICTORY_SKIP_SHADOWS`);
  - foliage (`VICTORY_SKIP_VEGETATION`);
  - distant stand-ins such as far models, impostors and far lights (`VICTORY_SKIP_DISTANT`);
  - planar reflections (`VICTORY_SKIP_REFLECTIONS`);
  - volumetric light and fog (`VICTORY_SKIP_VOLUMETRICS`);
  - particles (`VICTORY_SKIP_PARTICLES`);
  - decals (`VICTORY_SKIP_DECALS`).
- **Game world**, a new category:
  - pedestrian, traffic and parked-car density;
  - people and vehicle draw distance;
  - vehicle detail.

  They work through ScriptHook VI (`VICTORY_SCRIPTHOOK=1`) and a plugin that calls the game's own density and LOD functions. Neither is part of this release; without them the settings have no effect, and the editor warns when ScriptHook VI is off. Your character, your vehicle and mission characters are never changed. Prop draw distance was tried and removed because it crashes the game.
- **Parameter table tools** (Advanced): `VICTORY_PARAM_DUMP=1` writes the game's render parameter table (hash and value) to the data folder 60 and 180 s after start. `VICTORY_PARAMS=0xHASH=value,...` overrides entries. In 1.0.2.1 the table holds 86 water and wind settings, not detail levels.

All of these are listed in [docs/renderer-settings.md](renderer-settings.md).

## Known issues
- **#2: `0x80000003` 1-2 s into the intro on one RTX 4060 laptop.** The game stops on a missing asset. It does not reproduce here, and logs are needed.
- **DLSS Frame Generation without native DLSS and without a PC FSR DLL has no depth or motion vectors to use.** Choose NVIDIA DLSS (native) as the upscaler with it; the page warns about this.
- **There is no in-game toggle for frame generation.** `VICTORY_FRAMEGEN_X=0` leaves it off for the whole session.
- **Skip effects leave visible gaps** by design (no shadows, bare trees, the world ending at the detailed objects). Turn a switch off if the picture is too broken.

## Verified
- **In game (RTX 4060 8 GB):**
  - texture quality: the loading screen is visibly softer at Quarter, with no crash after the fix for texture-array views;
  - skip effects: working;
  - crowd and traffic densities: working.
- **Not yet checked in game:** people and vehicle draw distance and vehicle detail since prop draw distance was removed.
- **Automated tests:**
  - the launcher's 26 tests;
  - the runtime's texture-level, texture-view, effect-group and parameter-table tests.
