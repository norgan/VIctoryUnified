# VIctoryUnified 5.0.1

Fixes for controllers, DLSS Frame Generation and incomplete game folders. For the options added in 5.0.0 (texture quality, skip effects, Game world) see [the 5.0.0 notes](release-5.0.0.md).

## Fixes
- **Controllers work with mouse and keyboard on (the default).** XInput controllers (Xbox pads, and others through Steam Input or DS4Windows) were hidden from the game whenever mouse and keyboard was on, so they only worked with `VICTORY_MNK=0`. They now feed the same pad as the keyboard, and both play.
- **DLSS Frame Generation at 3x-6x on an RTX 40 card falls back to 2x.** The card refused the larger count at every frame, so no generated frame was ever shown.
- **An incomplete game folder is reported before PLAY.**
  - A folder with `game_scarlett_master.exe` but not the rest of the dump started the game without its config and stopped on the missing title DLLs.
  - The Play page now names any missing DLL, config file or archive, and keeps PLAY off until they are there. It also points to a folder inside that holds the whole dump.
  - With 1.0.2.1 it also compares the archives' sizes and the `data` and `pack` folders with a complete dump. It warns about any that look damaged or partly copied, in the Play page and in Messages at PLAY.

## Known issues
- **#2: `0x80000003` about 2 s into the intro on one RTX 4060 laptop, with a black 3D scene before it.** It's the game's own check for an asset that was never loaded. It does not reproduce with a complete dump; the new game-folder check should show a damaged file if there is one.
- **DLSS Frame Generation without native DLSS and without a PC FSR DLL has no depth or motion vectors to use.** Choose NVIDIA DLSS (native) as the upscaler with it; the page warns about this.
- **There is no in-game toggle for frame generation.** `VICTORY_FRAMEGEN_X=0` leaves it off for the whole session.
- **PlayStation and other non-XInput controllers** need Steam Input or DS4Windows.

## Verified
- **Automated tests:**
  - the launcher's 28 tests, including incomplete folders, a dump one folder too deep, and archives of the wrong size;
  - the runtime's input tests, including a controller beside mouse and keyboard.
- **Not yet checked in game:** a controller with mouse and keyboard on, and frame generation at 4x on an RTX 40 card.
