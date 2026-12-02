# VIctoryUnified 4.0.0

## New: Game Options replaces the F1 menu
- **One page for every game setting.** It's grouped into categories with checkboxes, dropdowns, sliders and number boxes. Each setting says what it does, and whether it mainly affects performance, quality or stability. The advanced categories start folded.
- **The Environment Variables editor at the bottom stays in sync with the controls**, in both directions and at once:
  - a control rewrites only its own line;
  - typing, pasting or deleting lines updates the controls;
  - deleting a line returns that setting to the game's own default.
- **Copy All Variables, Paste Configuration, Import, Export, Reset to Defaults and Undo.** There are also saved profiles, and everything is saved automatically.
- **Validation:**
  - invalid values block PLAY until they are fixed;
  - flagged as warnings: duplicate lines, variables this build does not read, the old F1 menu's variables, unknown variables (passed through as typed) and experimental switches.
- **PLAY starts the game with exactly what the page shows.** Hidden launch defaults are gone: the defaults are now visible lines. `VICTORY_*` variables from the launcher's own environment are no longer passed on, and the game ignores the old F1 menu's file.
- **The in-game F1 menu is gone.** The FPS counter, VSync, the F3 stats panel and the F4 trainer remain.
- The Upscaling & frame gen and Performance pages are folded into Game Options. Old launcher settings are converted on first start, with the same effect.
- Seven old F1 settings that this build never read now have no controls. The editor flags them if they appear. They are listed in [docs/renderer-settings.md](renderer-settings.md).

## Fixes
- **Crash before entering the world (`0xc0000094` at `+0x28f03e8`), issues #3 and #5, on NVIDIA and AMD.**
  - Cause: the launcher pointed the game at a PC FSR DLL in an empty `fsr` folder. The game's FSR upscaler then failed to start and divided by zero as the world finished loading.
  - Now the PC FSR DLL is used only when it is present; without it, the game's own upscaler runs.
  - The runtime also never lets that divisor be 0.
- **"NVIDIA DLSS (native)" now really upscales.**
  - In 3.0.0 and 3.0.1 it upscaled nothing.
  - DLSS now takes over the game's upscaling at the chosen quality (for example Performance: 960x540 to 1920x1080). No FSR DLL is needed.
  - Ported from VIctory-NVIDIA (GPL-3.0; see THIRD_PARTY.md).
- **Mouse capture Off now really releases the mouse.** Moving it over the game no longer turns the camera. Keys and bound mouse buttons still work.
- **The Mouse and keyboard switch now works.** `VICTORY_MNK=0` turns it off; before, nothing read the variable.

## Changes
- **Upscaler "Off":** full resolution with the game's own anti-aliasing.
- **No console window when the game starts.** The game's log streams into the launcher's Messages and is still written to the log file. Messages has a Copy button.
- **Tools: Export saves (.zip)**, which Import takes back.
- **`VICTORY_UNIFIED_HOME=<folder>`** keeps a separate test install, with its own settings, cache and saves.
- FidelityFX: the SDK's reactive-mask dispatch type is recognised.

## Known issues
- **#2: `0x80000003` 1-2 s into the intro on one RTX 4060 laptop.** The game stops on a missing asset. It does not reproduce here, and logs are needed.
- **DLSS Frame Generation without native DLSS and without a PC FSR DLL has no depth or motion vectors to use.** Choose NVIDIA DLSS (native) as the upscaler with it; the page warns about this.
- **There is no in-game toggle for frame generation now.** `VICTORY_FRAMEGEN_X=0` leaves it off for the whole session.

## Verified
- **Test setup:** RTX 4060 8 GB, Series S profile, render scale 0.5.
- **The #3/#5 crash:** 3.0.1 crashed after 81-88 s; 4.0.0 ran 200-300 s without a crash, both with and without native DLSS.
- **Native DLSS:** 1.00 upscalings by DLSS per frame, 0 failed, with a correct picture in the intro.
- **Automated tests:**
  - the launcher's 24 tests: bidirectional editing, bulk paste, duplicates, half-typed lines, validation, presets, old-settings conversion, exact launch environment, save export and import;
  - the runtime's FidelityFX, mouse and menu tests.
