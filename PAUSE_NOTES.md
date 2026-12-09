# PAUSE_NOTES

Branch: `cursor/tidewake-2.1-phase2a-music` (from `cursor/tidewake-rust-2.1-a41f` @ `66f6ae4`).

## Done
- Python 1.4.6 `music.py` v9 and `audio.py` SFX are ported into `rust/crates/tidewake/src/audio/` (NumPy 1.26 PCG64 + ziggurat, note tables, instruments, reverb/mix, 22050 Hz SFX bank seeded with `default_rng(11)`).
- Playback uses the existing music/SFX volume settings. `Audio.pick` crossfades at 0.22/s with `MUSIC_GAIN` 0.32: title Windward, day rotation Lighttide/Brightreef/Emberglow/Highmere every 170s, dusk>0.3 Emberglow, dusk>0.6 Dusktide, tutorial Firstlight, water Undertide, rain Rainwake, underground cave layer. Break/step sounds follow block material.
- `cargo test -p tidewake --release` with `-D warnings` passed: RNG matches NumPy, song lengths match, every SFX is finite and full-scale, each track’s 3s preview is non-silent with no NaNs and peak ≤ 0.891.

## In progress
- Full-song background render + disk cache is written but not timed or checked against a full Python `music.render` mix.
- `compare_audio.py` was started; the dump/compare run was interrupted, so there are no similarity numbers yet.
- Workspace `RUSTFLAGS="-D warnings" cargo test --workspace` (debug) was not run. No PR opened.

## Next steps
1. `TIDEWAKE_AUDIO_OUT=/tmp/tw-rs cargo test -p tidewake --release -- dump_` then `python3 rust/crates/tidewake/compare_audio.py /tmp/tw-rs`. Fix any SFX correlation that is not ~1.0.
2. Render one full song in Rust and Python (`music.render`) and report spectral/RMS similarity. The 3s preview is not the circular full mix.
3. `RUSTFLAGS="-D warnings" cargo test --manifest-path rust/Cargo.toml --workspace`.
4. Open the PR into `cursor/tidewake-rust-2.1-a41f`. Do not touch `tidewake-core`.
