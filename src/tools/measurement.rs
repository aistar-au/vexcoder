//! Optional counters for the matrix fixture, which starts a client for one pulse.
use super::memory::Memory;
use std::fs::{File, Metadata};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

static SAMPLE: OnceLock<Sample> = OnceLock::new();

struct Sample {
    scanned: AtomicU64,
    peak: AtomicUsize,
    single: AtomicBool,
}

pub(crate) fn begin() {
    if std::env::var("VEX_READ_METRICS").as_deref() != Ok("1") {
        return;
    }
    let sample = Sample {
        scanned: AtomicU64::new(0),
        peak: AtomicUsize::new(Memory::default().used()),
        single: AtomicBool::new(true),
    };
    if SAMPLE.set(sample).is_err() {
        // A shared process cannot attribute its budget to one pulse.
        if let Some(sample) = SAMPLE.get() {
            sample.single.store(false, Relaxed);
        }
    }
}

pub(crate) fn finish() {
    if let Some(sample) = SAMPLE.get()
        && sample.single.swap(false, Relaxed)
    {
        let _ = writeln!(
            io::stderr().lock(),
            "VEX_READ_METRICS {} {} {} {}",
            std::process::id(),
            sample.scanned.load(Relaxed),
            Memory::default().used(),
            sample.peak.load(Relaxed)
        );
    }
}

pub(super) fn held(bytes: usize) {
    if let Some(sample) = SAMPLE.get() {
        sample.peak.fetch_max(bytes, Relaxed);
    }
}

pub(crate) struct Measured<'a>(pub(super) &'a mut File);

impl Measured<'_> {
    pub(crate) fn metadata(&self) -> io::Result<Metadata> {
        self.0.metadata()
    }
}

impl Read for Measured<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.0.read(buffer)?;
        if let Some(sample) = SAMPLE.get() {
            sample.scanned.fetch_add(count as u64, Relaxed);
        }
        Ok(count)
    }
}

impl Seek for Measured<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.0.seek(from)
    }
}
