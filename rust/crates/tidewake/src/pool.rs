//! A fixed set of worker threads. Nearest columns run first.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering as Atom};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use tidewake_core::chunk::{self, Chunk};
use tidewake_core::columns::Generator;
use tidewake_core::settings::Settings;
use tidewake_core::stream::PaddedSnapshot;
use tidewake_mesh::MeshData;

pub enum Built {
    /// A freshly generated column. Meshes wait for a neighbour-aware remesh.
    Column { chunk: Chunk },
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
    inflight: AtomicUsize,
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
            inflight: AtomicUsize::new(0),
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

    /// True when no generate or remesh job is queued or running.
    /// Finished jobs may still sit in the drain list until `drain`.
    pub fn is_idle(&self) -> bool {
        let queue = self.shared.queue.lock().unwrap();
        queue.is_empty() && self.shared.inflight.load(Atom::SeqCst) == 0
    }

    /// Drop queued work the streamer no longer wants. In-flight jobs still finish
    /// and are ignored later if their column is out of range.
    pub fn retain_queued(&self, keep: impl Fn((i32, i32)) -> bool) {
        let mut q = self.shared.queue.lock().unwrap();
        let kept: BinaryHeap<Order> = std::mem::take(&mut *q).into_iter().filter(|order| keep(order.key)).collect();
        *q = kept;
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
                    shared.inflight.fetch_add(1, Atom::SeqCst);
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
            shared.inflight.fetch_sub(1, Atom::SeqCst);
            continue;
        }
        let lod = order.lod;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match order.work {
            Work::Generate { tutorial, seed, settings } => {
                let chunk = if tutorial {
                    tidewake_core::lesson::generate(key.0, key.1)
                } else {
                    let gen = Generator::new(seed, settings);
                    if lod {
                        chunk::generate_lod(&gen, key.0, key.1)
                    } else {
                        chunk::generate(&gen, key.0, key.1)
                    }
                };
                Built::Column { chunk }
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
        shared.inflight.fetch_sub(1, Atom::SeqCst);
    }
}
