//! Purpose: Read and analyze source files on the available cores.
//! Invariants: Each worker holds one source at a time. Results follow discovery order.
//! Verify: cargo test --locked --test parallel_scan --test hints_output

use crate::engine::ScannedFile;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

// Match the main thread's stack because catch_unwind cannot catch a stack overflow.
const STACK_SIZE: usize = 8 * 1024 * 1024;

type ScanResult = Result<ScannedFile, String>;

pub(super) struct Job {
    pub path: PathBuf,
    result: OnceLock<ScanResult>,
}

impl Job {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            result: OnceLock::new(),
        }
    }

    pub fn finish(&self, result: ScanResult) {
        assert!(self.result.set(result).is_ok(), "path scanned twice");
    }

    fn into_result(self) -> (PathBuf, ScanResult) {
        (
            self.path,
            self.result
                .into_inner()
                .expect("each path has a scan result"),
        )
    }
}

pub(super) struct Queue {
    jobs: Vec<Job>,
    next: AtomicUsize,
}

impl Queue {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        Self {
            jobs: paths.into_iter().map(Job::new).collect(),
            next: AtomicUsize::new(0),
        }
    }

    pub fn next(&self) -> Option<&Job> {
        self.jobs.get(self.next.fetch_add(1, Ordering::Relaxed))
    }

    pub fn run(&self, work: impl Fn() + Sync) {
        let workers = match self.jobs.len() {
            0 | 1 => 1,
            count => thread::available_parallelism()
                .map_or(1, usize::from)
                .min(count),
        };
        if workers == 1 {
            work();
            return;
        }
        thread::scope(|scope| {
            for _ in 0..workers {
                let builder = thread::Builder::new().stack_size(STACK_SIZE);
                if builder.spawn_scoped(scope, &work).is_err() {
                    work();
                    break;
                }
            }
        });
    }

    pub fn into_results(self) -> impl Iterator<Item = (PathBuf, ScanResult)> {
        self.jobs.into_iter().map(Job::into_result)
    }
}
