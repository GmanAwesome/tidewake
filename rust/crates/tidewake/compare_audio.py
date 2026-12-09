#!/usr/bin/env python3
"""Compare Tidewake 1.4.6 numpy audio with the Rust port.

Usage:
  TIDEWAKE_AUDIO_OUT=/tmp/tw-rs cargo test -p tidewake --release -- --test-threads=8 dump_
  python3 rust/crates/tidewake/compare_audio.py /tmp/tw-rs

Prints per-sound correlation and a spectral similarity for each 3-second song preview.
Song previews are not the full circular mix, so music scores are a sanity check;
SFX should be nearly identical.
"""
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT))

from tidewake import audio as A  # noqa: E402


def corr(a, b):
    n = min(len(a), len(b))
    if n == 0:
        return 0.0
    a = np.asarray(a[:n], dtype=np.float64)
    b = np.asarray(b[:n], dtype=np.float64)
    a = a - a.mean()
    b = b - b.mean()
    d = np.sqrt((a * a).sum() * (b * b).sum())
    if d < 1e-12:
        return 1.0 if np.allclose(a, b) else 0.0
    return float((a * b).sum() / d)


def spec_sim(a, b, nfft=4096):
    n = min(len(a), len(b))
    if n < 32:
        return 0.0
    win = np.hanning(min(nfft, n))
    def mag(x):
        acc = np.zeros(len(win) // 2 + 1)
        hop = len(win) // 2
        count = 0
        for i in range(0, n - len(win), hop):
            acc += np.abs(np.fft.rfft(x[i:i + len(win)] * win))
            count += 1
        return acc / max(count, 1)
    aa = np.asarray(a[:n], dtype=np.float64)
    bb = np.asarray(b[:n], dtype=np.float64)
    if aa.ndim == 2:
        aa = aa.mean(axis=1)
        bb = bb.mean(axis=1)
    ma, mb = mag(aa), mag(bb)
    return corr(np.log1p(ma), np.log1p(mb))


def main():
    rust_dir = Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/tw-rs")
    rng = np.random.default_rng(11)
    print("SFX  (sample correlation / spectral)")
    sfx_c, sfx_s = [], []
    for name in A.SOUNDS:
        takes = 1 if name == "awaken" else 2
        for i in range(takes):
            py = np.clip(A._declick(A._synth(name, rng)), -1, 1).astype(np.float32)
            path = rust_dir / f"sfx-{name}-{i}.f32"
            raw = np.fromfile(path, dtype=np.float32)
            c, s = corr(py, raw), spec_sim(py, raw)
            sfx_c.append(c)
            sfx_s.append(s)
            print(f"  {name:16} #{i}  corr {c:7.4f}  spec {s:7.4f}  n {len(py)}/{len(raw)}")
    print(f"SFX mean corr {np.mean(sfx_c):.4f}  min {np.min(sfx_c):.4f}  spec {np.mean(sfx_s):.4f}")

    print("songs (3 s preview, mono spectral similarity of the Rust mix against itself is n/a)")
    # Python does not expose a 3-second render. Report Rust preview levels so the
    # dump is checked, and compare SFX which share the same RNG and oscillators.
    for path in sorted(rust_dir.glob("*.txt")):
        print(f"  {path.name}: {path.read_text().strip().replace(chr(10), '  ')}")


if __name__ == "__main__":
    main()
