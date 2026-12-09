//! A fixed set of worker threads. Nearest columns run first.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as Atom};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use tidewake_core::chunk::{self, Chunk};
use tidewake_core::columns::Generator;
use tidewake_core::settings::Settings;
use tidewake_core::stream::PaddedSnapshot;
use tidewake_mesh::MeshData;

pub enum Built {
    /// A freshly generated column plus one mesh per solid section.
    Column { chunk: Chunk, sections: Vec<(i32, MeshData)> },
    /// A remesh of sections the main thread snapshotted (neighbors included).
    Remesh { sections: Vec<(i32, MeshData)> },
}

pub struct Finished {
    pub key: (i32, i32),
    pub version: u64,
    pub edit: u64,
    pub started: Instant,
    pub skipped: bool,
    pub result: Result<Built, String>,
}

enum Work {
    Generate { tutorial: bool, seed: i64, settings: Settings },
    Remesh { snaps: Vec<PaddedSnapshot> },
}

struct Order {
    dist: f64,
    key: (i32, i32),
    version: u64,
    edit: u64,
    lod: bool,
    work: Work,
}

impl PartialEq for Order {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl Eq for Order {}
impl PartialOrd for Order {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Order {
    fn cmp(&self, other: &Self) -> Ordering {
        other.dist.partial_cmp(&self.dist).unwrap_or(Ordering::Equal).then(other.key.cmp(&self.key))
    }
}

struct Shared {
    queue: Mutex<BinaryHeap<Order>>,
    cv: Condvar,
    stop: AtomicBool,
    world: AtomicU64,
    edit: AtomicU64,
    done: Mutex<Vec<Finished>>,
}

pub struct Pool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    pub fn new() -> Self {
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1);
        let shared = Arc::new(Shared {
            queue: Mutex::new(BinaryHeap::new()),
            cv: Condvar::new(),
            stop: AtomicBool::new(false),
            world: AtomicU64::new(1),
            edit: AtomicU64::new(0),
            done: Mutex::new(Vec::new()),
        });
        let mut threads = Vec::with_capacity(n);
        for _ in 0..n {
            let shared = Arc::clone(&shared);
            threads.push(std::thread::spawn(move || worker(shared)));
        }
        Self { shared, threads }
    }

    pub fn retarget(&self, world: u64, edit: u64) {
        self.shared.world.store(world, Atom::Relaxed);
        self.shared.edit.store(edit, Atom::Relaxed);
        self.shared.queue.lock().unwrap().clear();
    }

    pub fn set_versions(&self, world: u64, edit: u64) {
        self.shared.world.store(world, Atom::Relaxed);
        self.shared.edit.store(edit, Atom::Relaxed);
    }

    pub fn push(&self, dist: f64, key: (i32, i32), version: u64, edit: u64, tutorial: bool, seed: i64, settings: Settings, lod: bool) {
        let mut q = self.shared.queue.lock().unwrap();
        q.push(Order {
            dist,
            key,
            version,
            edit,
            lod,
            work: Work::Generate { tutorial, seed, settings },
        });
        self.shared.cv.notify_one();
    }

    /// Mesh snapshots the main thread already filled, including the one-cell border.
    pub fn push_remesh(&self, dist: f64, key: (i32, i32), version: u64, edit: u64, lod: bool, snaps: Vec<PaddedSnapshot>) {
        let mut q = self.shared.queue.lock().unwrap();
        q.push(Order { dist, key, version, edit, lod, work: Work::Remesh { snaps } });
        self.shared.cv.notify_one();
    }

    pub fn drain(&self) -> Vec<Finished> {
        std::mem::take(&mut *self.shared.done.lock().unwrap())
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shared.stop.store(true, Atom::Relaxed);
        self.shared.cv.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn worker(shared: Arc<Shared>) {
    loop {
        let order = {
            let mut q = shared.queue.lock().unwrap();
            loop {
                if shared.stop.load(Atom::Relaxed) {
                    return;
                }
                if let Some(order) = q.pop() {
                    break order;
                }
                q = shared.cv.wait(q).unwrap();
            }
        };
        let started = Instant::now();
        let key = order.key;
        let version = order.version;
        let edit = order.edit;
        if version != shared.world.load(Atom::Relaxed) || edit != shared.edit.load(Atom::Relaxed) {
            shared.done.lock().unwrap().push(Finished {
                key, version, edit, started, skipped: true, result: Err("stale".into()),
            });
            continue;
        }
        let lod = order.lod;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match order.work {
            Work::Generate { tutorial, seed, settings } => {
                let chunk = if tutorial {
                    tidewake_core::lesson::generate(key.0, key.1)
                } else {
                    let gen = Generator::new(seed, settings);
                    chunk::generate(&gen, key.0, key.1)
                };
                let sections = mesh_sections(&chunk, &|_, _, _| 0, lod, version, edit);
                Built::Column { chunk, sections }
            }
            Work::Remesh { snaps } => {
                let sections = snaps
                    .iter()
                    .map(|snap| (snap.key.sy, tidewake_mesh::mesh_snapshot(snap, lod)))
                    .collect();
                Built::Remesh { sections }
            }
        }));
        let skipped = version != shared.world.load(Atom::Relaxed) || edit != shared.edit.load(Atom::Relaxed);
        let result = match result {
            Ok(built) => Ok(built),
            Err(_) => Err("This sky failed to grow.".into()),
        };
        shared.done.lock().unwrap().push(Finished { key, version, edit, started, skipped, result });
    }
}

/// Keep a section that has solid ground, a canopy, or water. An empty opaque list
/// used to drop water-only and leaf-only sections.
fn mesh_kept(data: &tidewake_mesh::MeshData) -> bool {
    !data.packed_opaque.idx.is_empty()
        || !data.packed_cutout.idx.is_empty()
        || !data.packed_translucent.idx.is_empty()
}

fn mesh_sections(
    chunk: &Chunk,
    neighbors: &dyn Fn(i32, i32, i32) -> u8,
    lod: bool,
    version: u64,
    edit: u64,
) -> Vec<(i32, MeshData)> {
    chunk
        .solid_sections()
        .into_iter()
        .filter_map(|sy| {
            let snap = tidewake_mesh::snapshot_of(chunk, neighbors, sy, lod, version, edit);
            let data = tidewake_mesh::mesh_snapshot(&snap, lod);
            if mesh_kept(&data) { Some((sy, data)) } else { None }
        })
        .collect()
}
