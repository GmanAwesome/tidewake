<div align="center">

<img src="docs/screenshots/2.1/hero_ice_highlands.jpg" alt="A wide ice-and-snow highland of hexagonal islands, with waterfalls, frost trees, floating islets and a woolhop on the rim" width="100%">

# Tidewake 2.1

**An endless sky of floating hexagon islands to explore, mine, hunt, craft and build on.**

Tidewake 2.1 is a full Rust rewrite of the sky. One Windows exe, no Python, and a seed-grown archipelago that now reaches high into the clouds.

### [⬇ Download Tidewake 2.1 for Windows](https://github.com/GmanAwesome/tidewake/releases/download/v2.1.0/Tidewake-2.1-Windows.zip)

[What's new](#whats-new-in-21) · [Gallery](#gallery) · [Features](#features) · [Controls](#controls) · [Build from source](#build-from-source) · [Changelog](CHANGELOG.md)

</div>

---

## Download and play (Windows)

1. Download **[`Tidewake-2.1-Windows.zip`](https://github.com/GmanAwesome/tidewake/releases/download/v2.1.0/Tidewake-2.1-Windows.zip)** from the **[v2.1.0 release](https://github.com/GmanAwesome/tidewake/releases/tag/v2.1.0)**. Skip the green **Code → Download ZIP** button; that is the source tree.
2. Unzip it. The archive holds a single **`Tidewake.exe`** at the zip root. There is no game folder and nothing else to install.
3. Double-click **`Tidewake.exe`**.

If Windows shows **"Windows protected your PC"**, the game is not code-signed. Click **More info**, then **Run anyway**.

On first launch the title screen opens over a live sky. **Wander** lists **Your Skies**, which starts empty until you dream one. **Learn to play** opens the lesson island.

The soundtrack is composed in the background and cached for later launches. You can play while the songs finish.

Saves from Tidewake 1.x do not load in 2.1. Dream a new sky.

Skies are JSON files in a `skies` folder in the working directory. Double-clicking the exe uses the folder that holds `Tidewake.exe`. `settings.json`, `snapshots/`, and `skies/music-cache/` live with that folder. If graphics fail to start, the game writes `tidewake-error.log` next to the exe.

---

## What's new in 2.1

Tidewake 2.1 is a **full rewrite in Rust**, using **winit** for the window and **wgpu** for rendering. The Windows download is one statically linked exe, about 5 MB zipped, instead of the 73 MB Python 1.4.6 bundle.

- **A taller, denser sky.** Stacked islands of five sizes (tiny, small, medium, large, huge) fill the column, and the high-sky continuation carries those same sizes up toward **Y ≈ 700**.
- **Thirteen creature species**, each with its own movement and a per-animal personality: woolhop, pebblebeak, mossback, moss turtle, crystal beetle, islekit, gloomling, brute, skywhale, cloud ray, sky jelly, fairy, and the lesson-island guides. They graze, flee, flock, hide, and climb one-layer steps.
- **Rare follower woolhops.** About one woolhop in twenty will trail you, and a held treat keeps a follower close.
- **Hunting.** Left click strikes a creature. Woolhops drop fluff and raw hopmeat; other species drop their own items. A **Kiln** cooks raw hopmeat into roast hopmeat.
- **Items on the ground.** Breaking a block drops its items as little world pickups. Walk over them to collect, or press **Q** to toss what you hold.
- **Void-fall rescue.** Drop through the cloud sea and the clouds carry you back to a recent safe footing, with no fall sting.
- **F3** toggles a debug overlay (version, fps, position, realm, chunk counts).
- **F7** opens the admin panel in dev mode. Hover an item to see its name and what it is for.
- **Render distance** lives in Settings as **Detail distance** and **Far distance**, from 3 to 45 chunks. Opening Settings from pause keeps you in the sky you were playing. Lowering the distance unloads far columns.
- **Lumen Shard** is the new Windows app icon: a lilac hex prism.

Also carried forward from the 1.4 sky: twenty landscapes, caves, lakes, waterfalls, grand structures, Glimmer, sleeping spires, Lighttide and Dusktide, fishing, farming, and the lesson island.

---

## Gallery

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/2.1/title.jpg" alt="Tidewake 2.1 title screen over a live autumn and frost sky"><br><sub>Title screen, Tidewake 2.1</sub></td>
    <td width="50%"><img src="docs/screenshots/2.1/ice_rim_falls.jpg" alt="The rim of a snowy highland with waterfalls dropping into the cloud sea"><br><sub>Ice highland rim, seed 7</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/2.1/ice_dusk.jpg" alt="The same ice highland under a rose dusk sky"><br><sub>Turning to dusk over the highlands</sub></td>
    <td width="50%"><img src="docs/screenshots/2.1/autumn_lookout.jpg" alt="Autumn trees on a sandy island, with floating islets and a waterfall cliff beyond"><br><sub>Autumn Wilds lookout near spawn</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/2.1/high_sky_aerial.jpg" alt="Looking down from the high sky onto stacked hex islands of several sizes"><br><sub>High sky, looking down on stacked islands</sub></td>
    <td width="50%"><img src="docs/screenshots/2.1/stacked_islands.jpg" alt="High-altitude view of floating islands with tapered undersides"><br><sub>Stacked islands and tapered undersides</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/2.1/waterfall.jpg" alt="A waterfall pouring off a pale cliff into open sky"><br><sub>A waterfall that ends in the air</sub></td>
    <td width="50%"><img src="docs/screenshots/2.1/f3_debug.jpg" alt="F3 debug overlay showing fps, position, realm and chunk counts"><br><sub>F3 debug overlay</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/2.1/f7_admin_tooltip.jpg" alt="F7 admin panel with a hover tooltip for Rose Dye"><br><sub>F7 admin panel, hover tooltip on Rose Dye</sub></td>
    <td width="50%"><img src="docs/screenshots/2.1/item_drop.jpg" alt="A broken block's item sitting on the ground as a small pickup"><br><sub>A block drop waiting on the ground</sub></td>
  </tr>
</table>

<p align="center">
<img src="docs/screenshots/2.1/lumen_shard_icon.jpg" alt="Lumen Shard app icon at 256, 32 and 16 pixels" width="420"><br>
<sub>Lumen Shard, the 2.1 app icon</sub>
</p>

---

## Features

### A sky grown from a seed
- Type a seed, or leave it blank, and Tidewake dreams an endless archipelago of hexagonal prism islands.
- Continents, islands and skerries sit in twenty landscapes, from Meadow Isles and Amberwood to Blossom Vale, Autumn Wilds, Azure Fields and Golden Steppe.
- Caves, lakes and waterfalls cut the islands. Waterfalls stop in open air instead of drawing a line down to the clouds.
- New Sky sliders tune island size, thickness, sky density, terrain, mountains, caves, water, biomes, trees and Glimmer.

### Survival, building, and the tide
- Hold left click to mine. Right click places, uses, eats, opens doors, and works stations.
- Craft on the 2×2 pocket grid, or at a Tinker Bench. Smelt ore, sand, clay and hopmeat in a Kiln.
- Wanderer mode has hearts and food. Dreamer mode is the gentler sandbox.
- Fish with a rod, farm skywheat and berries, and sleep in a bed to set your waking spot.
- The sky turns between warm **Lighttide** and violet **Dusktide**. Gloomlings come out at dusk and fade in the light.

### Creatures, Glimmer, and spires
- Peaceful animals share the islands with dusk hunters. Hunt them for drops, or leave them be.
- Catch floating Glimmer, attune waystones, and press **G** to buy the next lasting gift.
- Wake sleeping spires to learn Glide, Updraft and Tidecall. The Path points at what to try next.
- **Learn to play** is a hand-built lesson island with stations, showpieces, and a friendly cast.

---

## Controls

| Key | Action |
|---|---|
| **W A S D** or arrows + mouse | Walk and look |
| **Space** | Jump · hold to glide once learned · climb vines or ladders |
| **Shift** | Crouch · move down while flying |
| **Ctrl** | Hurry |
| **C** | Move down |
| **Left click** (hold) | Mine · hit creatures |
| **Right click** | Place · use · eat · open a door or station |
| **1–9** / mouse wheel | Pick a hotbar slot |
| **E** | Backpack and crafting |
| **Q** | Drop the held item |
| **R** | Eat the held food |
| **J** or **Tab** | Journal |
| **P** | The Path |
| **T** | Tidecall (once learned) |
| **G** | Buy the next Glimmer gift |
| **V** or **F5** | First person / third person / looking at you |
| **/** | Type a command |
| **F1 · F2 · F3** | Hide HUD · snapshot · debug overlay |
| **Esc** | Pause (resume, settings, save and leave) |

Fullscreen is a Settings toggle.

<details>
<summary><strong>Dreamer mode, dev mode and commands</strong></summary>

<br>

Start a sky in **Dreamer** mode, or press **F4**, to break blocks instantly, take no damage and fly.

| Key | Action |
|---|---|
| **F4** | Dev mode on / off |
| **F7** | Admin panel (needs dev mode). Hover an item for its tooltip |
| **F** | Fly on / off (dev mode). Outside dev mode, **F** deposits the held item into an open station |
| **N** | Noclip |
| **[** / **]** | Fly slower / faster |

**Commands:** `/help` · `/seed` · `/dev` · `/fly` · `/noclip` · `/speed` · `/tide` · `/weather` · `/spawn` · `/give` · `/tp` · `/heal` · `/feed` · `/killmobs` · `/mobs` · `/fill` · `/clear` · `/undo` · `/pos1` `/pos2` · `/clearinv` · `/dreamer`

Most of those need **F4** first. `/help` opens the admin panel.

</details>

---

## Build from source

The Rust workspace lives in `rust/`. [rustup](https://rustup.rs) reads `rust-toolchain.toml` and installs the pinned toolchain (**1.100.0**).

```bash
git clone https://github.com/GmanAwesome/tidewake.git
cd tidewake/rust
cargo run --release -p tidewake
```

That builds and launches the same 2.1 game as the Windows exe. On Linux you need a windowing stack, ALSA, and a Vulkan or OpenGL adapter.

**Windows CI:** [`.github/workflows/tidewake-windows.yml`](.github/workflows/tidewake-windows.yml) tests the workspace, builds `Tidewake.exe` with toolchain 1.100.0, checks the embedded icon, and packs `Tidewake-2.1-Windows.zip`.

**Under the hood:** crates `tidewake-core`, `tidewake-mesh`, `tidewake-render` and `tidewake-ui`, with a `tidewake` binary. The world is pointy-top hex cells, 16×16-column chunks, 704 layers tall.

---

## Tidewake 1.4.6 (Python, legacy)

The original Python game is still in this repository, and **[1.4.6](https://github.com/GmanAwesome/tidewake/releases/tag/v1.4.6)** remains available as an older Windows zip (`Tidewake-1.4.6-Windows.zip`). That build unpacks to a `Tidewake` folder. 1.4.6 skies do not open in 2.1.

To run 1.4.6 from source you need **Python 3.12** (3.10+ should work) and a GPU with OpenGL 3.3:

```bash
git clone https://github.com/GmanAwesome/tidewake.git
cd tidewake
python -m venv venv
venv\Scripts\activate            # macOS/Linux: source venv/bin/activate
pip install -r requirements.txt
python main.py
```

On Windows you can also double-click `run.bat` once the requirements are installed.

The 1.4 Python gallery still lives under `docs/screenshots/` and `docs/v1.4/`. The pictures at the top of this page are the Rust 2.1 build.

---

## Changelog

**2.1.0** is the current release: the Rust rewrite, the single Windows exe, the taller sky, hunting, ground drops, void rescue, F3, F7 tooltips, render-distance settings, and the Lumen Shard icon.

The full history is in **[CHANGELOG.md](CHANGELOG.md)**. Every build is on the **[Releases](https://github.com/GmanAwesome/tidewake/releases)** page.

---

## Credits and notes

- Made by **[Gentry Irvin](https://github.com/GmanAwesome)**.
- Every shape, texture, sound and song is generated in code. There are no sampled instruments and no ripped image packs.
- The music is original. A hint of the folk tune **Korobeiniki**, which is in the **public domain**, runs through the soundtrack, and nothing is copied from other games.
- Fonts: **Comfortaa** and **Nunito** (SIL Open Font License, see `assets/fonts/OFL.txt`).
- Tidewake 2.1 is built with winit, wgpu, glam, rodio and fontdue. The 1.4.6 tree still uses pyglet, ModernGL, NumPy, Numba and pygame-ce.

<div align="center">

<sub>Made with care, and no cubes. ⬡</sub>

</div>
