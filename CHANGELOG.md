# Changelog

## 2.1.0 — 1 January 2027

The current release. Tidewake 2.1 is a full Rust rewrite for Windows.

- **Rust rewrite.** The game now runs as a native binary (`winit` + `wgpu`). The Windows download is a single `Tidewake.exe` inside `Tidewake-2.1-Windows.zip`. Unzip it and double-click; there is no Python install.
- **Taller sky.** Stacked islands still come in five size tiers, and the high-sky continuation carries them up toward Y ≈ 700.
- **Creatures.** Thirteen species with Minecraft-style behaviours and per-animal personalities. Rare woolhops follow the player.
- **Hunting and cooking.** Creatures drop meat and items. A Kiln cooks raw hopmeat into roast hopmeat.
- **Ground drops.** Breaking a block drops its items into the world to pick up.
- **Void-fall rescue.** Falling through the cloud sea returns you to a recent safe spot.
- **F3** debug overlay, **F7** admin panel with hover tooltips, and Settings sliders for detail and far distance.
- **Lumen Shard** app icon.
- Opening Settings from pause keeps the current sky. Lowering render distance unloads far chunks.
- Saves from Tidewake 1.x are not compatible.

The Python 1.4.6 tree remains in the repository as the legacy build.

## 1.4.6 — 26 November 2026

A previous release.

- **Fixed: My Skies wasn't empty on a fresh install.** The 1.4.5 download had been zipped from a folder that had already run the game, so it shipped a saved "The Lesson" sky (plus settings and a music cache). Release zips are now packed from a clean build with no `skies/`, `settings.json`, `music-cache/` or logs. My Skies also no longer lists the lesson island (it has its own button), so it shows only skies you made.
- **About 30% more structures in new skies.** Grand structures (balloons, sky cities, fortresses, world trees, villages, airships, watchtowers and the rest) now appear in 55% of regions instead of 42%. Smaller island builds appear in 65% of regions instead of 50%.
- Small builds now skip any spot where a grand structure lands, so the two never overlap.

## 1.4.5 — 26 November 2026

- **Fixed: the Windows build's Learn to play hung forever on "Dreaming The Lesson… 0%".** The lesson island builder read `tutorial.py` from disk at run time. The packaged game ships compiled code only, so every lesson chunk failed in the background and the loader retried forever. The list it needed is now a constant, and a test checks it against the source.
- If a sky's chunks keep failing to build, the loading screen now shows the error, writes the details to `tidewake-error.log` next to the exe, and lets Esc go back to the title.
- **The whole sky is populated.** New skies stack extra layers of large, medium, small and tiny islands over the usual continents and islands. Every island gets an independent random height, from just above the cloud sea up to about 480, so at any altitude there are islands of all sizes above, below and level with you, fading into the fog.
  - Stacked islands are checked against the terrain and against each other before they are placed. They keep clear air between them and never intersect or get cut in half.
  - Their undersides taper to long points like the main islands.
- **Spike cleanup.** Thin one-cell rock spikes no longer hang under island rims. Lone rim columns are kept shallow, and a column may hang at most 4 layers below its deepest neighbour, so the tapered tails stay but needles don't. Waterfalls are unchanged. `tools/pillar_scan.py` checks generated chunks for leftover spikes.
- Far-away terrain (LOD) draws each stacked island on its own, instead of one solid pillar from the lowest island in a column to the highest.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.

## 1.4.5-test — 26 November 2026

A pre-release fix build, superseded by 1.4.5.

- Fixed: in the Windows build, **Learn to play** hung forever on "Dreaming The Lesson… 0%". The lesson island builder read `tutorial.py` from disk to see which blocks the stations already use. The packaged game only ships compiled code, so every lesson chunk failed in the background and the loader retried forever. The list is now a constant, checked against the source by a test.
- If a sky's chunks keep failing to build, the loading screen now says so. It shows the error, writes the details to `tidewake-error.log` next to the exe, and Esc goes back to the title, instead of spinning at 0%.
- New test: the lesson island builds with no `.py` source files readable, which simulates the frozen build.

## 1.4.4 — 26 November 2026

A previous release. Skies from 1.4 through 1.4.3, and from the 1.4.4-test pre-release, still load and keep their original terrain. New skies use generator v6.

### Worlds (generator v6)

- Islands are about 50% larger, and their undersides go deeper. Island shelves spread through a 500-layer column, with surfaces up to about 440 and a ceiling of 482. A few more tiny islets float at many heights for depth.
- Waterfalls end in the air below their island instead of drawing long lines to the cloud sea.
- There are four new landscapes: Blossom Vale, Autumn Wilds, Azure Fields and Golden Steppe. Five new foliage blocks bring new colours: Blossom, Autumn, Frost, Violet and Golden Canopy.
- Trees come in clearly different sizes:
  - small bush-trees
  - medium trees in new shapes (round blossom, tall autumn, frosted cone, flat-topped golden acacia, violet lavender)
  - rare huge trees 18–34 layers tall: oaks, cedars, willows with vines, acacias and glowing toadstools
- Grand procedural structures are seeded, so no two match:
  - huge hot air balloons in many envelope shapes and colour patterns, with basket, deck, boat or cabin gondolas, ropes and a glowing burner
  - sky cities, floating fortresses, world trees with branch huts, robed colossi and megaspires
  - leviathan and airship wrecks, titan ruins, villages, flying airships and watchtowers

  The smaller structures from 1.4.4-test still spawn too.

### Building and creatures

- 123 new blocks: 16 dyes and six decorative families with a dyed variant of each (patterned tile, terrazzo, woven panel, stained glass, crystal lamp, banner). The rest are plasters, metals, lattices, bounce jellies, checkers, stripes, shimmer cloud, cosmic star and the five canopies.
- New sky-island creatures: sky jellies, cloud rays, moss turtles, crystal beetles and skittish islekits.
- Rare wonders: a sky-whale skeleton, a clockwork tower, an upside-down hanging keep, a ring harbor, a crystal cathedral and a waterfall temple.

### Glimmer

- The Glimmer Font is now the **Tidewell**. Old saves keep theirs, with the same block id.
- How the loop works:
  - Walk into a floating mote to catch Glimmer.
  - Spend 1 Glimmer to attune a waystone. Travel between attuned waystones is free.
  - Spend 2–4 Glimmer at a Tidewell on a lasting gift for that sky.
- The toasts say what to do next, and the Tidewell screen has a short "How Glimmer works" box.

### Lesson island

- The lesson island is packed with showpieces that together use every placeable block. They include a rainbow plaza and cosmic clocktower, a 16-colour bazaar, a Hall of Stones ziggurat, a stained-glass conservatory, a giant turtle monument, a bounce park with a sky funfair, an observatory, a treehouse grove, a windmill, a hedge maze, a floating sky castle and a block gallery.
- A friendly cast of creatures lives there. No hostiles.

### Fixes

- Talk bubbles grow to fit their text, and starting a conversation keeps the NPC in view.
- The first cloud rescue in a sky no longer stings, and a hint appears before you step off a shore.
- Glass plus any dye makes stained glass of that colour on the 2×2 backpack grid.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.

## 1.4.4-test — 25 November 2026

A playtest build, superseded by 1.4.4. Skies from 1.4, 1.4.1, 1.4.2 and 1.4.3 still load and keep their original terrain. These changes apply to new skies (generator v5) and the lesson island.

- New skies use generator v5: standard and medium islands grow about 30% in footprint and depth, and a rare huge-continent tier appears a few times per sky (around 350–500 cells across) with mixed biomes, peaks near 300, valleys and lakes. v4 stays for 1.4.3 saves; the lesson island and title showcases stay pinned.
- 118 new building blocks (material IDs 129–246): 16 dyes, six decorative families with a dyed variant of each (patterned tile, terrazzo, woven panel, stained glass, crystal lamp, banner), plus plasters, metals, lattices, bounce jellies, checkers, stripes, shimmer cloud and cosmic star.
- New landscape and sky structures that use those blocks: hamlets, watchtowers, shrines, windmills, lighthouses, markets, gardens, observatories, ruin towers, sky temples, airship wrecks, chained forts, balloon platforms, crystal pinnacles and lantern clusters, plus short bridges between close shores. They appear on generator v5 only.
- The lesson island is larger and more spread out, with a plaza, themed stations, a path and a bridge to the shrine knoll. A cheap distant floating citadel sits on the horizon from spawn as a teaser for the wider world.
- Playtest fixes (see PLAYTEST-1.4.4.md): talk bubbles grow to fit their text, starting a conversation steps you back so the NPC stays in view, the first cloud rescue in a sky no longer stings, a short shore hint appears before you step off, and glass plus any dye now makes that color of stained glass on the 2×2 backpack grid.
- Rare wonders on generator v5: a sky-whale skeleton, a clockwork tower, an upside-down hanging keep, a ring-shaped harbor, a crystal cathedral, and a waterfall temple. A few also appear as title-screen builds (Clockwork Spire, Crystal Nave, Whalebone Isle, Hanging Keep, Ring Harbor), still pinned to generator v3 terrain.
- New sky-island creatures: sky jellies, cloud rays, moss turtles, crystal beetles and skittish islekits, with simple AI and modest spawn caps.
- The Glimmer Font is now the Tidewell, and the Glimmer loop is spelled out: walk into a floating mote to catch Glimmer, spend 1 to attune a waystone (travel between attuned waystones is free), and spend 2–4 at a Tidewell on a lasting gift for that sky. Every mote can be caught, the toasts say what to do next and how much more you need, and the Tidewell screen has a short "How Glimmer works" box. Old saves keep their Font (same block id).
- The lesson island is packed with big showpieces that together use every placeable block: a rainbow plaza and cosmic clocktower, a 16-colour bazaar, a Hall of Stones ziggurat, a stained-glass conservatory garden, a giant turtle monument, a bounce park with a sky funfair, an observatory, a treehouse grove, a windmill, a hedge maze, a woolhop statue, a floating sky castle, path arches and a block gallery, with flowers, trees and a friendly cast of creatures. No hostiles.
- New skies use generator v6: islands are about 50% larger again, undersides go deeper, and island shelves spread through a 500-layer column (surfaces up to about 440). A few more tiny islets float at many heights. Skies from v1–v5 keep their terrain exactly.
- Grand procedural structures on generator v6, seeded so no two match: huge hot air balloons (many envelope shapes, striped or patched in the dyed blocks, with baskets, decks, boat or cabin gondolas, ropes and a glowing burner), sky cities, floating fortresses, world trees with branch huts, robed colossi, megaspires, leviathan and airship wrecks, titan ruins, villages, flying airships and watchtowers.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.



## 1.4.3 — 25 November 2026

A previous release. Skies from 1.4, 1.4.1 and 1.4.2 still load and keep their original terrain. These changes apply to new skies (generator v4).

- The lesson island is no longer uniquely slow. Eight tutorial people were being remeshed from scratch every frame; their poses are cached now.
- New skies use generator v4: each island is a discrete, spaced object with its own centre, radius and a rounded underside, so volumes do not intersect and coasts no longer follow a grid-aligned cut plane. The sky mixes large irregular continents (hundreds of cells across, with walkable relief and trees) with medium and small islands. Older skies stay on v1–v3; the lesson island and title showcases stay on the land they were built for. Surfaces stay walkable, and peaks still reach about 300.
- The wanderer starts as a plain, unclothed base figure. The hips are part of the body: several stepped cheek boxes sit partly into the lower torso, with a centre cleft, a rounded lift, and a taper into the thighs. Clothing and gear appear only once crafted or found and equipped.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.


## 1.4.2 — 25 November 2026

Skies from 1.4 and 1.4.1 still load and keep their original terrain. These changes apply to new skies (generator v3).

### Worlds

- Neighbouring islands at different heights are separated by sky, instead of sharing a tall vertical wall. The old 30–60-layer seams are gone in the metric test (2,533 such neighbouring pairs in 1.4.1 over the playtest windows, none in v3).
- Some island surfaces now reach layer 300, with a wide spread from low shelves in the thirties up to those peaks. The world column height is 360; older 128-layer chunks grow on load. You still spawn on mid-height land.
- Large islands have real relief: rolling hills, ridges, peaks, valleys, and mesas with eroded slopes, in mostly 1–2-layer steps.

### Presentation

- The eight hand-built title scenes sit on the new generator. The Sky-boat Dock is a larger, easier-to-spot boat with a cleared quay, the Twin Isles Bridge is a longer crossing, and leftover trunks are cleared from the Lighthouse Cottage's inland angle. Camera paths are still checked for clipping.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.


## 1.4.1 — 25 November 2026

A polish release on top of 1.4. Skies from 1.3 still load and keep their original terrain. These changes apply to new skies.

### Worlds

- Islands sit at a much wider range of heights, each on its own shelf, so neighbouring isles can tower or drop away. You still spawn on mid-height land, not the tallest peak.
- Floating islands have rounded, tapering undersides and a solid lip, instead of thin or gappy bottoms.
- Caves no longer punch holes in the island sides. After carving, the hull is sealed, and only a few cobble-framed mouths open onto the walking surface.
- Biomes have richer ground cover: grass, wildflowers, mushrooms, pebbles, shrubs, reeds and the occasional signpost, clustered to suit each landscape.

### Play

- The lesson island is larger and more directed. Teachers stand in the open, not inside blocks, and they only start a conversation when you right-click them. A short hint can still point you at that.
- Creatures no longer bounce or shake in place. They sit on the real floor.
- Lanterns and lamps stay in the light list, so their glow no longer flickers out among many other lights.
- Doors hang as a thin double leaf through the middle of the hex and swing open as a pair.

### Presentation

- Block textures are mapped in hex space. Tops are centred on the cell, sides run cleanly from bottom to top, log end-grain sits in the middle of the hex, and the old wrapping seams are gone.
- The grey boxes on the title screen are gone.
- Each launch opens the title screen on a different showcase, skipping the one you saw last time, then rotates as before.
- Eight hand-built title scenes now sit on the current generator: the Lighthouse Cottage (rebuilt), a Cliffside Tavern, a Windmill Farm, a Sky-boat Dock, a High Keep, a Rose Temple, a Cedar Treehouse and a Twin Isles Bridge. Their camera paths are checked so the orbit does not clip through blocks or leaves, or hide the build behind a hill for long.

Windows builds still embed a Common Controls v6 manifest and the app icon in the exe.

## 1.4 — 25 November 2026

A full release. Skies from 1.3 still load and keep their original terrain. New skies use the 1.4 generator.

### Worlds

- Eight more landscapes: Saltwind Flats, Cedar Highlands, Lavender Downs, Cinder Spires, Chalk Barrens, Starfall Veil, Cloudstep Isles and Verdigris Canyons (sixteen in all).
- New skies are thicker and more varied, with sliders for island size and thickness, mountains, caves, water, trees, Glimmer and more (0–100, with 50 as the usual middle).
- A structure framework plants settlements, temples, standing stones, buried chambers and moored sky boats, weathered as intact, abandoned, ruined or overgrown.
- Many new blocks: woods and stones for the new landscapes, glass, slabs, stairs, walls, fences, doors, ladders, thatch, lamps and more. Material IDs were only appended, so older skies stay compatible.
- Trees are taller, with canopies high enough that you can walk underneath most of them.
- Cave amount and size can still be turned up, but the islands keep a solid shell so max settings no longer lace the cliffs.
- Buried chambers always have lamps, so the room is visible at the bottom of the shaft.

### Play

- A hand-built lesson island, opened from Learn to play, walks you through moving, gathering, crafting, doors, fishing, farming and Glimmer.
- Glimmer motes, waystones for travel, and the Glimmer Font for lasting gifts. At the usual mid setting, a light daytime trickle remains, and dusk is still the richer time to gather.
- Fishing with a craftable rod, bites that vary by landscape and tide, and a slightly more generous hook window.
- Farming: a hoe, tilled beds, skywheat, sweetroot and berry crops, with a chest of starters on the lesson island.
- The Path tracks what you have done and quietly points at what to try next.
- Skywhales drift between islands, and fairies glow near flowers as dusk comes on. Both are peaceful, and they stay off the lesson island.
- F5 cycles first person, third person and looking-at-you. The figure you see wears only what you actually hold or have found. The admin panel is on F7 (still needs dev mode).
- Sleeping on a bedroll at dusk fades to black, then eases through a dawn instead of snapping the light.
- In Dreamer mode, middle-click removes an item from your inventory.

### Presentation

- The title screen has an animated logo, clearer type, and a rotating backdrop: the Lighthouse Cottage and a handful of strong seeds on the new generator.
- Four new procedural songs join the soundtrack (Firstlight, Undertide, Rainwake, Highmere), in different keys and moods, including a lesson-island theme, swimming and rain. The music cache is v9.
- A cohesion pass on the HUD (toasts and the control hint no longer overlap), the skywhale silhouette, and the front-view face.

Windows builds embed a Common Controls v6 manifest and the app icon in the exe.

## 1.3.4

Title-screen showcase: the Lighthouse Cottage, a golden-hour orbit camera, and builds picked at random.

## 1.3.3 and earlier

The six-song soundtrack, procedural textures, far-island LOD, survival, crafting and the first hex sky. Older notes are on the [Releases](../../releases) page.
