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
    missing = 0
    for name in A.SOUNDS:
        takes = 1 if name == "awaken" else 2
        for i in range(takes):
            path = rust_dir / f"sfx-{name}-{i}.f32"
            if not path.exists():
                missing += 1
                continue
            py = np.clip(A._declick(A._synth(name, rng)), -1, 1).astype(np.float32)
            raw = np.fromfile(path, dtype=np.float32)
            c, s = corr(py, raw), spec_sim(py, raw)
            sfx_c.append(c)
            sfx_s.append(s)
            print(f"  {name:16} #{i}  corr {c:7.4f}  spec {s:7.4f}  n {len(py)}/{len(raw)}")
    if sfx_c:
        print(f"SFX mean corr {np.mean(sfx_c):.4f}  min {np.min(sfx_c):.4f}  spec {np.mean(sfx_s):.4f}")
    elif missing:
        print(f"  no sfx dumps in {rust_dir} ({missing} files absent)")

    py_dir = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    if py_dir is None:
        print("pass a directory of Python int16 .npy mixes to compare full songs")
        return
    print("songs (full mix, int16 correlation / log-spectral / max abs sample delta)")
    from tidewake import music as M
    corrs = []
    for name in M.SONGS:
        py_path = py_dir / f"{name}.npy"
        rs_path = rust_dir / f"{name}-full.pcm"
        if not py_path.exists() or not rs_path.exists():
            print(f"  {name}: missing {py_path.exists()=} {rs_path.exists()=}")
            continue
        py = np.load(py_path)
        rs = np.fromfile(rs_path, dtype="<i2").reshape(py.shape)
        c = corr(py, rs)
        s = spec_sim(py.astype(np.float64).mean(axis=1), rs.astype(np.float64).mean(axis=1))
        delta = int(np.max(np.abs(py.astype(np.int32) - rs.astype(np.int32))))
        corrs.append(c)
        print(f"  {name:12} corr {c:.6f}  spec {s:.6f}  max|d| {delta:5d}  identical {np.mean(py == rs):.4f}")
    if corrs:
        print(f"song mean corr {np.mean(corrs):.6f}  min {np.min(corrs):.6f}")


if __name__ == "__main__":
    main()
