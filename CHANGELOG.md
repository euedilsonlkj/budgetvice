# Changes

## 1.0.3, Edilson's edition (31 December 2026)

- A test of what each effect costs on this card: with "Teste de FPS" on, F8 in the game turns 17 of the game's settings
  down one after the other, twice, and writes the frame rates to `logs\teste-de-fps.txt`. Nothing stays changed.
- White rooms: in very bright ones the stand-in for indirect light fed itself (`self=0.9` instead of 0.8 in
  `engine\ambient-live.txt`).
- The logs of the last three failures are kept (`logs\queda-1.log` to `queda-3.log`).
- Only frames of 0.15 s or longer are noted in the log, not nearly every one: it took 80 MB in four hours.
- A word of warning when the folder lies in OneDrive.

## 1.0.2, Edilson's edition (31 December 2026)

- At its first start the launcher looks for saves of another port of the same family, such as Vodka, and offers to copy
  them. The original stays as it is, and saves that are here already are moved to a backup folder.

## 1.0.1, Edilson's edition (31 December 2026)

A modified copy of BudgetVice 1.0.0 by Fahad0141. The engine is the same; only the launcher differs.

- The launcher speaks Brazilian Portuguese.
- With 20 or more processor threads, the engine sizes its own pool of workers by the memory that is free when the game
  starts, instead of a fixed 4, and uses 3 instead of 2 while playing. Lines of your own in `vice.ini` still win. Not
  measured yet.
- GitHub builds the program (`.github/workflows/build.yml`).

## 1.0.0 (24 December 2026)

The first version under this name. It is built on PascalVODKA. Where a number is not compared with PascalVODKA by name, it
is from this program without and with the change.

**New**

- `vice.exe`: asks for the game folder, resolution, quality, frame generation, textures, shadows, traffic and full
  screen, prepares the shaders and starts the game. It replaces the installer, the old launcher and the start scripts.
- A newer base: VODKA 0.9.1 and what PascalVODKA added up to 0.9.16.

**Faster and smoother**

- A test build of 23 December made 18.1 fps on average where PascalVODKA 0.9.13 made 14.3, and 6 frames of 0.1 s or longer
  instead of 26 (eight views, one run each; the video memory below is from the same runs). It did not have the fixes for
  stutter and loading below yet.
- The game's 3D models are drawn with less work: a whole frame takes 58.9 instead of 65.8 ms on the same route. The patch
  behind it, meshemu by JamieTheAnything and cicicitroen, was reworked for this: [what is new in
  it](https://github.com/Fahad0141/budgetvice/blob/main/third-party/meshemu/CHANGELOG.md).
- Two sets of fixes for long frames while driving: the worst 1 % rose from 8.0 to 9.4 fps with the first (together with
  three changes of VODKA 0.9.1), and from 10.0 to 11.9 fps with the second.
- Buildings and textures load sooner at 150 km/h: buildings typically have their full detail after 0.9 s instead of 2.0. This
  costs 1.6 fps there, a little less than half of it because more is drawn.
- Generated pictures reach the screen even when the card is full: 99 % of them in fast drives instead of 50 %.
- The game keeps its normal speed down to 10 fps; without this it goes into slow motion below 15.

**Better picture**

- Trees: 36 % less flicker while standing in the forest, with frame generation on.
- Generated pictures flicker less and keep narrow lights at night (in recorded frames).
- The city's own lights at night, and cleaner light indoors.
- Pieces of the ground that were missing are drawn, and far fewer floors, walls and roads are missing while shaders are
  still being prepared.

**Less memory**

- 4,502 MB of video memory where PascalVODKA 0.9.13 takes 5,589, and in 12 checks never over what Windows allows it
  (PascalVODKA: in 9 of 11). The pool for the game's render targets takes 889 MB instead of 1,346.

**Taken out**

- What only the base projects needed: their launcher, installer, Linux files, benchmark tools and upkeep documents.

[docs/history.md](docs/history.md) has every change in detail, with who wrote it and how to switch it off.
