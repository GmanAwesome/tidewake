# Pause notes — Tidewake 2.1 phase 2c (UI and gameplay)

Branch: `cursor/tidewake-2.1-phase2c-ui-gameplay` (from `cursor/tidewake-rust-2.1-a41f` at `66f6ae4`).

This tree was committed mid-port. `RUSTFLAGS="-D warnings" cargo test --workspace` was started and not finished. Do not treat this SHA as green.

## Done

- Inventory slot rules in `rust/crates/tidewake-core/src/bag.rs`, matching Python `inventory.py`: pick, place, merge, swap, right-click split / place-one, shift-click between hotbar and the 27-slot bag, craft match, take output, recipe fill. Tests in that file pass (`cargo test -p tidewake-core --lib`).
- Save carries `bag` (27) plus tool `uses`. `give` / `give_stack` respect stack size. Craft book exposes stack size, tool flag, fresh uses, recipe list, and ingredient names.
- UI layouts in `rust/crates/tidewake-ui/src/inventory.rs` for backpack (9 + 27 + 2×2 + output + recipe book), 3×3 bench, kiln (input / fuel / output, burn and progress), chest, and the Path tree. Layout tests pass (`cargo test -p tidewake-ui --lib`).
- Screens: `Kiln`, `Chest`, `Path`. Pause “The Path” emits `OpenPath`. Interface scale is applied by shrinking the layout viewport (`interface_scale`). Title tagline baseline moved up so it clears Leave at 720p.
- Game wiring started in `rust/crates/tidewake/src/play.rs` and `game.rs` / `main.rs`: open 2×2 (E) and 3×3 (right-click Tinker Bench), kiln and chest screens, Path (P), Q drop, Tab/J journal, Tidecall as a 30s ×25 clock (`advance_tide`) instead of +180s, gloomlings no longer spawned at login (dusk spawner in `tick_gloom`), spire offerings via `offer_spire`, farming hydration / rolled harvest, fishing `roll_catch`, mote catch gives Glimmer items, waystone spends them.

## In progress (not verified)

- Full workspace compile. Likely fixes: unused imports in `play.rs`, `stir_spire` removal already done, `world_screen` added, kiln `burn_max`, VSync `set_vsync`, fps sleep in `main.rs`.
- Shift-click into chest/kiln is implemented but not tested. Drag-release places on a different slot; same-slot release does not put the stack back (Python is click-to-pick, click-to-place).
- Item icon atlas is still blocks only. Non-block items still use the old shape fallback in `draw_item`.
- Screenshots of backpack, bench, recipe book, kiln, chest, and Path were not captured.
- No PR yet. Base should be `cursor/tidewake-rust-2.1-a41f`.

## Next steps

1. `cd rust && RUSTFLAGS="-D warnings" cargo test --workspace` and fix every warning and error. Windows CI must be green.
2. Confirm `play.rs` shift-click: chest and kiln must not also run the backpack hotbar/bag swap. `shift_slot` matches on screen first; re-read it if a stack lands in the wrong place.
3. Icon atlas: extend `tidewake-render/src/icons.rs` past 1024 (ids 256–334). Port `tidewake/icons2d.py` pixel art (stick, ingot, gem, lump, berries, pie, tools, hoe, rod) and point `draw_item` at atlas cells for those ids. Update the `uv_rect` test (atlas size changed).
4. Exercise in game: E backpack, right-click bench, recipe click-to-fill, kiln and chest slots, P and the pause Path button, T tidecall (30s hurry, stops at the tide boundary), gloomlings only when dusk > 0.55 and fewer than 6, spire ring wants (crystal, bloom, vine, clay, mossrock, cloudstuff, lantern, water).
5. Settings: frame limit sleep, VSync present mode, UI scale 0–4. Confirm the 720p tagline is fully on screen.
6. Screenshots via `TIDEWAKE_FRAMES` / `TIDEWAKE_SHOT` (add a preview hook if needed). Commit, push, open the PR into `cursor/tidewake-rust-2.1-a41f`.

Avoid: `music.rs` / `sfx.rs` (call existing `Cue` only), tidewake-core worldgen, `config.rs`, `stream.rs`, world fog, `game.rs` `begin` / `find_spawn`, leaf shader in `packed.rs`.
