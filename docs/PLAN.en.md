# Development plan — a modern Railroad Tycoon II clone in Rust

> English translation of [`PLAN.md`](PLAN.md). The Portuguese original is the reference; if the two disagree, it wins.

## 1. Goal

Reimplement Railroad Tycoon II Platinum in Rust, faithful to the original's gameplay and its isometric 2D ("fake 3D") view, modernised for current hardware:

- Native rendering at any resolution: 1080p, 1440p, 4K and ultrawide, with a scalable UI (100–300%).
- The same simulation: economy, cargo, cities, industries, stock market, AI and scenarios.
- Modern quality-of-life features (section 7).
- Assets loaded at run time from an original install of the game, redistributing nothing, on the same model as OpenRCT2 and OpenTTD.

**Inviolable constraint:** `/home/pedryvo/Games/railroad-tycoon-2` is read-only. Analysis uses a copy in `re/bin/` (ignored by git), and extracted assets go to `assets-extracted/` (also ignored).

## 2. What we already know (first survey)

| Item | Observation |
|---|---|
| Executable | `RT2_PLAT.EXE.orig`: PE32 i386, GUI, MSVC, base `0x400000`, 2,945 functions (1,837 without thunks), no symbols. sha256 `510b9e44…7e474`. The other EXEs are versions patched for resolution and will be ignored. |
| Sections | `.text` 1.2 MB · `.data` ~300 KB (the balancing tables should be here) · small `.rsrc` |
| Containers | `data/RT2.PK2` (85 MB), `RT2_06.PK2`, `RT2_09GO.PK2`, `RT2_11PL.PK2`. The game loads them all through `.\data\*.pk2` (string at `0x55d500`). The format is proprietary: the directory starts with a size field and the blobs have an entropy of ~7.1–7.3, so they must be compressed. This is the **first RE target**. |
| Maps and saves | `maps/*.MAP`, `games/*.GAM`: the header has the magic `0x233C` followed by the scenario name. |
| Text | `default2.lng` and `credits2.lng`: plain text with numbered lines, easy to read. |
| Video | `anim/*.smk` (Smacker), which ffmpeg decodes. |
| Audio | `data2/*.mp3` (music) and `.MP2` (effects, probably inside the PK2 files or loose). |
| Graphics | **Pre-rendered** isometric sprites in their own format ("LAD": 8-bit indexed, RLE per line, several layers), plus palette banks, in `docs/formats/pk2-contents.md`. The `.m3d` files in `data2/Miles` are only Miles 3D audio plugins, not models. For high resolution the strategy is high-quality upscaling (xBRZ/ScaleFX, or AI models run offline) generated once into a cache, with optional HD sprite packs later. The UI, text and terrain are generated natively at any resolution. |
| Docs | `Manual.html`, `Strategy Guide.html`, `editor3.txt`. A valuable source of formulas and rules, to be cross-checked against the code. |

## 3. Proposed architecture

A Cargo workspace with small crates and clear boundaries:

```
railroad/
├─ crates/
│  ├─ rt2-formats/     # pure parsers: PK2, LNG, MAP/GAM, LAD sprites, palettes, audio. No game I/O, 100% testable.
│  ├─ rt2-sim/         # deterministic simulation (no graphics, no wall clock, seeded RNG, fixed-point arithmetic where the original uses it)
│  ├─ rt2-render/      # wgpu: terrain, track, sprites (with upscaling), isometric orthographic camera
│  ├─ rt2-ui/          # scalable UI (layout in logical points × scale factor), skinned with the original art
│  ├─ rt2-audio/       # music and effects (kira or rodio)
│  ├─ rt2-game/        # binary: loop, states, input, glue between sim/render/ui
│  └─ rt2-tools/       # CLIs: rt2-extract, rt2-inspect, converters, formula dumps
├─ re/                 # reverse engineering
│  ├─ symbols.toml     # function names/types/comments (source of truth, versioned)
│  ├─ notes/           # notes per subsystem
│  └─ bin/             # copy of the EXE (gitignored)
└─ docs/
   ├─ PLAN.md
   ├─ formats/         # specification of each file format
   └─ spec/            # specification of each subsystem (pseudocode + constants + source address)
```

**Recommended technical decisions:**

- **Rendering:** `wgpu` + `winit`, no Bevy. This is a 2D/orthographic game with a deterministic simulation, and a large engine would bring frequent API changes and needless coupling. With wgpu we have full control to generate terrain and track procedurally and to render models with the isometric orthographic camera.
- **Simulation separate from rendering** from day one, with a fixed tick. This allows headless tests, replays, speeding up and pausing time and, later, lockstep multiplayer.
- **UI:** a simple retained system of our own, with layouts in logical units and arbitrary scale. The original art is reused with high-quality filtering (xBR/FSR-like in a shader), and fonts are vector (`cosmic-text` or `fontdue`). `egui` is only for debug tools.
- **Assets:** on first run the game points at the original install, extracts the assets and builds a converted cache in `~/.local/share/railroad/`.
- **Game data** (locomotives, cargo, industries, scenarios) is kept in RON/TOML extracted from the original, which enables mods.

## 4. Phases and milestones

Each phase ends with a verifiable deliverable and conventional commits.

### Phase 0 — Foundation (short)
- Cargo workspace, `rust-toolchain.toml` and local CI (`cargo fmt`, `clippy -D warnings`, `cargo nextest`).
- Agent definitions in `.claude/agents/*.md` with each one's model (section 6).
- RE persistence: Ghidra sessions through REA are ephemeral and annotations are lost on close, so `re/symbols.toml` is the source of truth. A script applies everything back through `set_addresses_names`/`set_comment` at the start of each session.
- **Done when:** `cargo build` and the checks pass, and an open → apply symbols → close cycle works.

### Phase 1 — File formats and extraction
1. **PK2:** find the routine that opens `.\data\*.pk2`, document the directory (likely name hash, offset and size) and the compression algorithm, and recover the hash function to map names. Deliverable: `rt2-extract` lists and extracts every file.
2. **Images and palettes** inside the PK2 files (formats to be identified).
3. **LAD sprites and palettes:** decode the layers, tie each sprite to its palette and build the upscaling pipeline for the cache.
4. **MAP/GAM:** heightmap, terrain types, cities, industries, track and the complete save state.
5. **LNG:** string table, including a PT-BR translation as a bonus.
5b. **Fonts (`font*.dat` in the PK2 files):** the original draws all text with its own bitmap fonts, without GDI. Decode the format to measure sizes, spacing and metrics (screen layout depends on them) and to offer an optional "classic" mode. The clone's default is free (OFL) vector fonts of a similar style, rasterised at native resolution with `glyphon`/`cosmic-text`, sharp at any UI scale.
6. Smacker and audio through ffmpeg (converted into the cache).
- **Done when:** 100% of the PK2 entries are extracted, a debug viewer shows sprites, palettes and maps, the parsers have round-trip tests, and `docs/formats/*.md` are written.

### Phase 2 — Decompilation by subsystem
**All** 2,945 functions (1,837 without thunks) are classified (library, render/UI, simulation), and **every simulation function must be specified**, without exception (see section 11). The order of attack follows strings and xrefs, with this priority:

| Priority | Subsystem | Output |
|---|---|---|
| P0 | Main loop, time and calendar, RNG | `spec/time.md`, `spec/rng.md` |
| P0 | Terrain, map and construction cost | `spec/terrain.md` |
| P0 | Track, stations and signalling | `spec/track.md` |
| P0 | Train movement, physics and breakdowns | `spec/trains.md` |
| P0 | Cargo: production, demand, prices and delivery | `spec/cargo.md` |
| P1 | Cities and industries: growth and construction | `spec/economy-world.md` |
| P1 | Finance: company, shares, bonds and stock market | `spec/finance.md` |
| P1 | Competitor AI | `spec/ai.md` |
| P2 | Scenarios, events, victory conditions and editor | `spec/scenarios.md` |
| P2 | UI: screens, flows and shortcuts (behaviour, not code) | `spec/ui.md` |

- Each spec carries pseudocode, constants and tables from `.data`, and the source address of each rule.
- Validation: with `wine` + `gdb`/`winedbg` running the original EXE, we capture real values (e.g. the revenue of a delivery) and compare them with the spec.
- **Done when:** the P0 specs are reviewed and every formula has a reference test with data from the original.

### Phase 3 — Graphics engine (in parallel with Phase 2)
- Window, isometric camera with continuous zoom and smooth scrolling, and terrain rendering from the heightmap.
- Track, cities, industries and trains rendered from the upscaled sprites, with sharp filtering at any zoom.
- HiDPI and scaling: tested at 1080p, 1440p, 4K and ultrawide.
- **Done when:** an original `.MAP` opens and can be navigated at 60+ fps in 4K.

### Phase 4 — Playable simulation (vertical slice)

**Player actions to cover** (all with the same rule and cost as the original, through `Command`):
- Track: build (single, double, electrified, bridges, earthworks), demolish and bulldoze.
- Stations: build (three sizes) and buy support buildings (water tower, sand tower, roundhouse, restaurant, hotel and others; `terrain-track.md` 2.4).
- **New buildings and industries:** in the original this is **editor only** (`cmd_execute` 0x17, tool 7, types 24–121; `docs/spec/commands.md`). During a game the player builds only stations. Building industries in a game remains a possible modern option, off in faithful mode.
- **Buying existing industries** (LNG 1283/2336; command 0x2d), including in bulk, and selling them (for half). Requires the Expert industry model, permission 0x5706b9, one of the 41 buyable types, the territory right and enough cash.
- **Territory rights** for buying buildings (LNG 2288/2461).
- Trains: buy (locomotive and cars), set stops and loads, replace the locomotive, sell.
- Finance: bonds, shares (buy, sell, issue, buy back), dividends, personal share purchases and mergers.

- Build track and a station, buy a train, set up a route, deliver cargo and get paid.
- Time passes, the economy reacts and there is a basic financial report.
- **Done when:** you can play 10 years on an original map with numbers close to the original's in the reference tests.

### Phase 5 — Complete game
- Every screen and menu, the stock market, AI, events, scenarios and campaign.
- Save/load in our own (versioned) format and **import of original `.GAM` files**.
- Map and scenario editor.
- Music, effects and intro videos.

### Phase 6 — Modernisation and polish
- The features of section 7, performance, packaging (AppImage/Flatpak and a Windows build) and player documentation.

## 5. Reverse-engineering strategy

1. **Anchors:** strings (file names, UI and error texts), imports (DirectDraw, DirectSound, Miles `Mss32.dll`, Smacker) and tables in `.data`.
2. **Propagation:** move up and down the call graph from the anchors, naming functions and structures and recording everything in `re/symbols.toml`.
3. **Specification, not translation:** the goal is to understand the rules and rewrite them in idiomatic Rust, not to transliterate the assembly.
4. **Dynamic verification:** use breakpoints in the original through wine+gdb to confirm values.
5. **Traceability:** every rule in the Rust code cites the spec, and every spec cites the source address.

## 6. Agents and models (saving tokens)

Each kind of task goes to the cheapest model that handles it well. Agents are defined in `.claude/agents/` with their `model` fixed in the frontmatter.

| Agent | Model | Tasks |
|---|---|---|
| `architect` (main session) | Opus 5.5 | Architecture, decisions, review of the P0 specs, integration, triage of what to delegate |
| `re-analyst` | Sonnet 5.5 | Decompile and understand a subsystem through REA, write `docs/spec/*.md` and `re/symbols.toml` |
| `re-deep` | Opus 5.5 | Only for what is algorithmically hard: PK2 compression, the hash function, train physics, AI |
| `format-engineer` | Sonnet 5.5 | Implement parsers in `rt2-formats` from the specs, with tests |
| `rust-implementer` | Sonnet 5.5 | Implement `rt2-sim`, `rt2-render` and `rt2-ui` modules from the specs |
| `bulk-labeler` | Haiku 5.5 | Mechanical tasks: sweep strings and xrefs, name trivial functions (wrappers, getters, CRT), catalogue extracted files |
| `test-writer` | Haiku 5.5 | Reference tests from tables and values already documented |
| `reviewer` | Sonnet 5.5 | Code and spec review before each significant commit |

**Economy rules:**
- Agents get a narrow task and the exact files to read, and return only the conclusion (spec or diff), not dumps.
- The specs in `docs/spec/` are the shared memory: an implementation agent reads the spec and does not redo the RE.
- CRT/MSVC and library functions (Miles, Smacker, DirectX) are identified early and skipped. This should cut a large share of the 2,945 functions (1,837 without thunks).
- Parallel work only between independent subsystems (e.g. RE of `cargo` while `terrain` is being implemented).

## 7. Proposed modernisations

**Essential**
- Any resolution and aspect ratio, scalable UI, HiDPI and windowed/borderless full-screen modes.
- Continuous zoom (the original has fixed levels), smooth scrolling and 90° camera rotation.
- Adjustable game speed and pause on any screen.
- Autosave, multiple slots and saves with metadata and a thumbnail.
- Remappable shortcuts.

**Gameplay (without changing the default balance)**
- Drag-to-build track with pathfinding and a cost preview, and undo of the last construction.
- Map overlays: supply and demand for each cargo, profit per section, congestion.
- Route and fleet manager: consist templates, bulk locomotive replacement.
- Fuller charts and financial reports.
- Configurable notifications and an event history.

**Platform**
- [x] Setup screen (first run and from the menu): detects installs of the original (Steam, GOG, Lutris, Wine prefixes, the usual Windows folders), lets you pick the folder with the native picker (the xdg portal on Linux, which also solves Flatpak access), validates the files (the expected PK2 and EXE, with a clear message about what is missing), remembers the choice and has a Play button; uses the project logo (`docs/assets/logo.svg`, rasterised at screen resolution); with no folder configured, it opens this screen instead of exiting with an error in the terminal
- Native Linux and Windows, gamepad and Steam Deck support.
- Mods through RON/TOML data.
- Localisation: English and PT-BR.
- Accessibility: colour-blind palettes and font size.
- Lockstep multiplayer (in 1.0 by the user's decision of 2026-10-23), feasible because the simulation is deterministic.

## 8. Risks

| Risk | Mitigation |
|---|---|
| Hard PK2 compression or obfuscation | Attack it first, with the strongest model. Plan B: capture already-decompressed files from memory through wine+gdb |
| Simulation fidelity | Reference tests against the original running in wine |
| Number of functions | Triage by anchors and discarding CRT and libraries |
| Ephemeral Ghidra sessions | `re/symbols.toml` versioned and re-applied each session |
| Legal question | No original asset in the repository; the clone requires a legitimate copy of the game |

## 9. Immediate next steps

1. Phase 0: workspace, agents and symbol persistence.
2. Phase 1.1: RE of PK2 (`re-deep`) in parallel with triage of CRT and library functions (`bulk-labeler`).
3. A working `rt2-extract`, to unblock everything else.

## 10. Practices adopted from OpenRCT2

Research done on 2026-10-22, when OpenRCT2 was at v0.5.6. What is worth copying, in order of priority:

| # | Practice | In OpenRCT2 | Here | When |
|---|---|---|---|---|
| 1 | **Command layer** | Every state mutation is a serialisable `GameAction` | Every change to the simulation goes through an `enum Command`. It is the basis for replays, undo and multiplayer | When `rt2-sim` is created |
| 2 | **Replays as regression tests** | `.parkrep`: seed, commands per tick and a state checksum; the suite runs on every PR; `replay_normalise` rewrites the checksums after intentional changes | Our own replay format, "golden" tests in `rt2-sim` and an `rt2 replay bless` subcommand | Format together with `rt2-sim`; the bulk of replays during Phase 4 |
| 3 | **Verifiable determinism** | x86 and x64 checksums diverge, so CI only checks x64 | In the simulation: no `HashMap` iteration, no wall clock and a seeded RNG. Integers or fixed point by default; float only where the original uses it, and no transcendental libm functions. CI on two architectures | From the first `rt2-sim` commit |
| 4 | **State snapshots and diffs** | A ring buffer of 32 snapshots to debug desyncs | A test helper that compares two states field by field. Also used to compare with the original in Wine | Phase 4 |
| 5 | **Differential testing against the original** | OpenRCT2 started by injecting a DLL into `rct2.exe` and replacing function by function | We will not host the EXE. Instead we compare our simulation's state with the original's (wine+gdb) for the same inputs, one subsystem at a time | Phases 2 and 4 |
| 6 | **Finding the original install** | `rct2Path`, the `set-rct2` command and automatic Steam and Flatpak detection | `rt2 set-path`, GOG, Lutris and Steam detection, and a sha256 check of the PK2 files | Phase 3 |
| 7 | **Manifest of free assets** | `assets.json` with the URL and sha256 of separate repositories (OpenMusic, OpenSFX, objects) | The same model for any generated or free data that does not come from the game | After 1.0 |
| 8 | **Own save format and a separate importer** | `.park` in chunks with `target-version`, `min-version` and a digest; `.sv6`/`.sc6` are only imported | Native save in chunks with a target and minimum version. The `.GAM`/`.MAP` importer lives in `rt2-formats`, separately | Phase 5 |
| 9 | **Data-driven objects** | `.parkobj` in JSON, falling back to the original binary objects | Locomotives, cargo and industries defined in RON/TOML, with the loader for the original data as one backend | Phase 4 |
| 10 | **Fixes of original bugs behind flags** | Fixed bugs marked `(original bug)` in the changelog; game options and cheats stored in the save | Faithful mode by default. Every deviation has a named flag, and the save and replay record the rules version, so old replays stay valid | Phase 4 |
| 11 | **CLI as an RE and CI tool** | `simulate`, `convert`, `sprite`, `scan-objects`, `--headless` | `rt2 simulate <save> <ticks>` (prints the checksum), `convert`, `sprite`, `scan-assets` | `sprite` and `convert` in Phase 1; `simulate` in Phase 4 |
| 12 | **Changelog and PR hygiene** | `changelog.txt` with `- Feature/Improved/Change/Fix: [#n] text`, checked in CI; a PR template asking about AI use | `CHANGELOG.md` in the same style, PR and issue templates and CI with fmt, clippy and tests | **Now** |
| 13 | **Documented crate split** | `libopenrct2`, `openrct2-ui`, `openrct2-cli`, with a readme per directory | We already follow this split. The rule: `rt2-sim` depends on neither UI nor I/O | Ongoing |
| 14 | **Versioned scripting API** | JS plugins (Duktape) with `kPluginApiVersion` and published TypeScript types | Rhai or WASM after 1.0. Until then, keep a clear determinism boundary | After 1.0 |
| 15 | **Localisation flow** | Only `en-GB.txt` in the main repository; translations in a separate repository, merged nightly | All UI text in string tables from the start. A separate repository once there are translators | Structure now, flow after 1.0 |

**Not verified in the research:** the plugin sandbox model and whether there is a single "fix original bugs" option.

## 11. Fidelity: the executable is the reference

The manual and the strategy guide (`docs/reference/manual-rules.md`) are there for hints and names. **The rule is what the executable does.** When the manual differs from the code, the code wins, and the difference is noted in the spec.

**Full simulation coverage**
- `re/coverage.toml` classifies each of the 2,945 functions (1,837 without thunks): `lib` (CRT, Miles, Smacker, DirectX), `platform` (window, input, files), `render`, `ui` or `sim`, with a state: `unknown`, `named`, `spec` or `verified`.
- Phase 2 goal: 100% of functions classified and 100% of `sim` functions at `spec`. The percentage is shown in the README.
- How to regenerate and edit: `docs/re-workflow.md` (`re/scripts/dump_program.sh` → `re/scripts/classify.py`).
- Constants and tables (locomotive attributes, cargo, industries, costs) are extracted from the data (the EXE's `.data` and files in the PK2s), never typed in from the manual.

**Three levels of verification**
1. **Function by function, under emulation:** pure functions of the EXE (price, interest, physics and production formulas) run in isolation in an x86 emulator (Unicorn). They get thousands of random inputs, and the output is compared bit for bit with the Rust implementation. Tool: `rt2-oracle`, in `crates/`.
2. **The save as oracle:** load a `.GAM` in the original (Wine), advance N days by automation and save, then do the same in the clone and compare the two states field by field. This needs the complete `.GAM` importer, which becomes a priority along with the simulation.
3. **Long-term replays:** detect accumulated divergence. Every divergence needs a documented cause; without one it is treated as a bug.

**Determinism equal to the original's**
- The RNG is replicated exactly: same algorithm, seed and call order.
- **Floating point:** we need to find out whether the simulation uses x87 float and at what precision. DirectX usually puts the FPU in single precision. If so, the arithmetic is emulated with the same rounding.
- Bugs of the original are replicated in faithful mode and fixed only behind flags (section 10, item 10).

**Realistic goal:** identical formulas, rules and RNG, proven by levels 1 and 2. A whole game identical bit for bit for decades is the ultimate goal, but the AI and the update order may make that hard. So the rule is that no divergence goes unexplained.

## 12. Scope of version 1.0 (decided on 2026-10-23)

The user decided that every item below goes into 1.0, including multiplayer (decision of 2026-10-23). Each item marked `[x]` must be implemented, tested (including through the real input path, for interface items) and documented.

**Complete game**
- [x] Every screen in the inventory (`docs/reference/screens.md`) done, including the multiplayer ones
- [x] Intro videos (Smacker)
- [x] Starting camera as in the original: decode the save's view block (`0x8819`, 16 dwords read by `0x467bd0`/`0x467fd0`), focus on the starting city when opening campaigns and scenarios, and store the current camera when saving
- [x] Main window with the original's look (reference: the user's screenshot of 2026-10-23): the original art's metal frame and pipes in 9-slice, central box tabs with icons, cash and date boxes, the right-hand box with logo and portrait, a compass rose turning with the camera, city names in cream-yellow with a shadow and the company line in the central box. Adaptable to any resolution and scale; it need not be identical.
- [x] Options to fix bugs of the original, with faithful mode as default; each fix has a name and the save/replay records the rule set used
- [x] A fidelity case of 10 years (or more) identical to the original

**Modern gameplay** (without changing the default balance)
- [x] Undo the last construction
- [x] Map overlays: the original layers, plus supply and demand per cargo, profit per section and congestion
- [x] Fleet manager: consist templates and bulk locomotive replacement
- [x] Fuller charts and financial reports
- [x] Configurable notifications and event history

**Platform**
- [x] Gamepad and Steam Deck
- [x] Mods: game data (locomotives, cargo, industries, buildings, effects) exportable from the EXE to TOML and loadable from mod packs, with the EXE as the default
- [x] Accessibility: colour-blind palettes, font size independent of UI scale, captions for sound cues
- [x] Packaging: AppImage and Flatpak on Linux, plus the tarballs and the Windows zip
- [x] Windows: installer (Inno Setup) with a Start menu shortcut, uninstaller and the project icon embedded in the `.exe`, plus the portable zip; winget manifest. macOS: `.app` with an icon in a `.dmg`. Code signing (Windows and Apple notarisation) depends on the user's decision
- [x] Player guide (installation, first steps, differences from the original, modern features) in the six languages

**Multiplayer** (between copies of the clone; it does not talk to the original's DirectPlay)
- [x] Reverse engineering of the original's multiplayer rules: game options (K3), what changes in the simulation with several humans (local person and company, `0x467bd0`/`0x467fd0`, pause, speed, host approval), network messages and chat; spec in `docs/spec/multiplayer.md`
- [x] Deterministic lockstep: only commands travel, scheduled a few ticks ahead; periodic state checksum and desync detection with a dump of the state diff (`crates/rt2-net`, `rt2_sim::net`, `docs/spec/multiplayer.md` section 10, `docs/net-protocol.md`; phase 1, no interface)
- [x] Network: host and clients over TCP (or QUIC), direct connection by IP and port; tolerance of delay and loss; disconnection without bringing the game down (the AI or the host takes over the company) (TCP with std + threads, an abstract transport with an in-memory implementation, host migration; NAT and server discovery are left to the interface)
- [x] Screens K1–K3 and H3: multiplayer menu, connection, setup with approval and per-player ping, character choice; in-game chat
- [x] Joining mid-game and reconnecting (the host sends the save and the pending commands)
- [x] Saving and loading multiplayer games (the simulation already stores the identity `+0x54d` and assigns persons by identity on load, `World::net_assign_humans`; the lobby flow and the phase 2 interface are still missing)
- [x] Tests: two or more headless instances on the same machine playing a replay and ending with identical checksums, in CI; a test with simulated loss and delay (`crates/rt2-net/tests/`: memory and TCP on localhost, 2 and 3 instances, loss, delay, jitter and duplication, disconnection, migration, mid-game join, reconnection; plus `real_game.rs` with the game data, local; the commands played are a sequence of commands, not a replay file)

**Quality**
- [ ] A round of play-testing by the user with campaigns from start to finish, and the bugs found fixed
- [ ] Performance: 60 fps in 4K on the largest maps, saves loading in under 1 s
