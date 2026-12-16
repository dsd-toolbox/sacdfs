// SPDX-License-Identifier: GPL-3.0-or-later

//! The 32-bit profile's stage split (#518), without FUSE: CPU time of each stage of a 6-channel
//! read, in one process, so that the same numbers from the x86_64 and the i686 build give the
//! 32-bit penalty of each stage.
//!
//! ```sh
//! cargo run --release --example stage_32bit -- IMAGE [PASSES]
//! ```
//!
//! Stages, each repeated PASSES times (default 40) and reported as CPU seconds per audio second
//! (median of five groups):
//! - `dst+dsf`: a fresh tree and engine (1 thread, no cache) read every DSF file of the
//!   multichannel area: DST decoding plus sacdfs's DSF layout;
//! - `pcm-fast`, `pcm-precise`: the same DSD, frame by frame as the filesystem calls it, through
//!   the converter at the default rate (176.4 kHz), 40 kHz cutoff;
//! - `scan`: the fresh tree and engine of a `dst+dsf` pass without the reads (subtract it);
//! - `copy`: one pass over the decoded DSF bytes (memory bandwidth, the floor of any stage).
//!
//! Prints a SHA-256 of each stage's output so that builds can be checked to be byte-identical.
//!
//! With `STAGE_PROFILE=STAGE` and `STAGE_PROFILE_OUT=FILE` set (Linux on x86 or x86_64 only), only
//! that stage runs, and a sampling profiler records where its CPU time goes: a 1 ms CPU-time timer
//! (`ITIMER_PROF`) stores the interrupted instruction address, and FILE gets one line per address
//! (file address, samples) for `scripts/prof_32bit.py` to name by function. This stands in for
//! `perf` and valgrind, which the CI runners do not have.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use sacdfs::disc::Tuning;
use sacdfs::engine::Engine;
use sacdfs::pcm::{Converter, FRAME_BYTES, Filter, PcmConfig};
use sacdfs::track::Reader;
use sacdfs::tree::{MULTICHANNEL, Output, SourceDir, Tree};
use sha2::{Digest, Sha256};

/// User and system CPU seconds of this process (all its threads).
fn cpu() -> f64 {
    sacdfs::platform::cpu_seconds()
}

/// Every DSF file of the multichannel area, read in full on a fresh tree and engine.
fn read_area(image: &Path) -> Vec<Vec<u8>> {
    let tree = Tree::with_options(SourceDir::scan(image).unwrap(), Tuning::default(), Output::dsf_only());
    let mut files: Vec<_> = tree
        .all_files()
        .into_iter()
        .filter(|(p, _)| p.parent().is_some_and(|d| d.ends_with(MULTICHANNEL)))
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(!files.is_empty(), "no multichannel area");
    let engine = Engine::new(1, 0).unwrap();
    files
        .into_iter()
        .map(|(_, f)| {
            let reader = Reader::new(Arc::clone(&f));
            let mut out = Vec::with_capacity(f.size as usize);
            while (out.len() as u64) < f.size {
                let (data, _) = reader.read(&engine, out.len() as u64, 1 << 20).unwrap();
                assert!(!data.is_empty());
                out.extend_from_slice(&data);
            }
            out
        })
        .collect()
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// A DSF file's DSD as interleaved MSB-first frames, as the converter takes them.
fn frames(dsf: &[u8]) -> (usize, Vec<u8>) {
    let ch = u32_at(dsf, 52) as usize;
    let per = (u64_at(dsf, 64) / 8) as usize;
    let mut planes = vec![Vec::with_capacity(per); ch];
    for group in dsf[92..].chunks(4096 * ch) {
        for (c, b) in group.chunks(4096).enumerate() {
            planes[c].extend(b.iter().map(|x| x.reverse_bits()));
        }
    }
    let n = per / FRAME_BYTES;
    let mut dsd = vec![0u8; n * FRAME_BYTES * ch];
    for (c, p) in planes.iter().enumerate() {
        for (i, &b) in p[..n * FRAME_BYTES].iter().enumerate() {
            dsd[i * ch + c] = b;
        }
    }
    (ch, dsd)
}

fn convert(ch: usize, dsd: &[u8], filter: Filter, h: &mut Sha256) {
    let cfg = PcmConfig { filter, ..PcmConfig::default() };
    let mut conv = Converter::new(ch as u8, &cfg);
    let mut pcm = vec![0u8; conv.frame_bytes()];
    let fb = FRAME_BYTES * ch;
    let n = dsd.len() / fb;
    let frame = |f: usize| &dsd[f * fb..(f + 1) * fb];
    for f in 0..n {
        let prev = f.checked_sub(1).map(frame);
        let next = (f + 1 < n).then(|| frame(f + 1));
        conv.convert(prev, frame(f), next, &mut pcm);
        h.update(&pcm);
    }
}

/// The sampling profiler of `STAGE_PROFILE` (see the top of this file).
#[cfg(all(target_os = "linux", any(target_arch = "x86", target_arch = "x86_64")))]
#[allow(unsafe_code)]
mod sampler {
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const CAP: usize = 1 << 18;
    static PCS: [AtomicUsize; CAP] = [const { AtomicUsize::new(0) }; CAP];
    static TAKEN: AtomicUsize = AtomicUsize::new(0);

    /// The SIGPROF handler: stores the interrupted instruction address. Atomics only, so it is
    /// async-signal-safe.
    extern "C" fn on_prof(_: libc::c_int, _: *mut libc::siginfo_t, ctx: *mut libc::c_void) {
        let uc = ctx.cast::<libc::ucontext_t>();
        // SAFETY: the kernel hands an SA_SIGINFO handler a valid ucontext_t. Its mcontext begins with
        // the general registers in the kernel's sigcontext order, in which the instruction pointer is
        // register 14 on x86 (REG_EIP, 32-bit words) and 16 on x86_64 (REG_RIP, 64-bit words), the
        // same for glibc and musl.
        let pc = unsafe {
            let regs = std::ptr::addr_of!((*uc).uc_mcontext);
            #[cfg(target_arch = "x86")]
            let pc = *regs.cast::<u32>().add(14) as usize;
            #[cfg(target_arch = "x86_64")]
            let pc = *regs.cast::<u64>().add(16) as usize;
            pc
        };
        let i = TAKEN.fetch_add(1, Ordering::Relaxed);
        if i < CAP {
            PCS[i].store(pc, Ordering::Relaxed);
        }
    }

    fn timer(usec: libc::suseconds_t) {
        let t = libc::timeval { tv_sec: 0, tv_usec: usec };
        let it = libc::itimerval { it_interval: t, it_value: t };
        // SAFETY: setitimer reads the itimerval passed by reference; the old value is not asked for.
        let rc = unsafe { libc::setitimer(libc::ITIMER_PROF, &raw const it, std::ptr::null_mut()) };
        assert_eq!(rc, 0, "setitimer");
    }

    /// Install the handler and start the 1 ms CPU-time timer.
    pub fn start() {
        // SAFETY: an all-zero sigaction is a valid value (empty mask, no flags) that is filled in
        // below; the handler only touches atomics.
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_prof as *const () as usize;
            sa.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            assert_eq!(libc::sigaction(libc::SIGPROF, &raw const sa, std::ptr::null_mut()), 0, "sigaction");
        }
        timer(1000);
    }

    /// Stop the timer and write the samples to `out`: a header, then `ADDRESS COUNT` per line, with
    /// the address as in the executable file (the load base taken off a position-independent one).
    pub fn stop(out: &str) {
        timer(0);
        let n = TAKEN.load(Ordering::Relaxed).min(CAP);
        let exe = std::fs::read("/proc/self/exe").unwrap();
        let pie = u16::from_le_bytes([exe[16], exe[17]]) == 3; // ET_DYN
        let path = std::fs::read_link("/proc/self/exe").unwrap();
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        let base = maps
            .lines()
            .filter(|_| pie)
            .find(|l| l.ends_with(path.to_str().unwrap()) && l.split_whitespace().nth(2) == Some("00000000"))
            .map_or(0, |l| usize::from_str_radix(l.split('-').next().unwrap(), 16).unwrap());
        let mut counts = std::collections::HashMap::new();
        for pc in PCS.iter().take(n) {
            *counts.entry(pc.load(Ordering::Relaxed).wrapping_sub(base)).or_insert(0u64) += 1;
        }
        let mut text =
            format!("# samples {n} (lost {}) pie {pie} base {base:#x}\n", TAKEN.load(Ordering::Relaxed) - n);
        for (a, c) in counts {
            writeln!(text, "{a:#x} {c}").unwrap();
        }
        std::fs::write(out, text).unwrap();
    }
}

#[cfg(not(all(target_os = "linux", any(target_arch = "x86", target_arch = "x86_64"))))]
mod sampler {
    pub fn start() {
        panic!("STAGE_PROFILE needs Linux on x86 or x86_64");
    }
    pub fn stop(_: &str) {}
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(args.len() >= 2, "usage: stage_32bit IMAGE [PASSES]");
    let image = Path::new(&args[1]);
    let passes: usize = args.get(2).map_or(40, |p| p.parse().unwrap());
    let group = passes.div_ceil(5);

    let dsf = read_area(image);
    let decoded: Vec<(usize, Vec<u8>)> = dsf.iter().map(|f| frames(f)).collect();
    let ch = decoded[0].0;
    let audio: f64 = decoded.iter().map(|(c, d)| (d.len() / (FRAME_BYTES * c)) as f64 / 75.0).sum();
    println!(
        "target {} | {} files, {ch} channels, {audio:.3} s of audio | {passes} passes in 5 groups",
        std::env::consts::ARCH,
        dsf.len()
    );

    let profile = std::env::var("STAGE_PROFILE").ok();
    let row = |name: &str, f: &mut dyn FnMut(&mut Sha256)| {
        if profile.as_deref().is_some_and(|p| p != name) {
            return;
        }
        if profile.is_some() {
            sampler::start();
        }
        let mut per = Vec::new();
        let mut h = Sha256::new();
        for _ in 0..5 {
            let t = cpu();
            for _ in 0..group {
                f(&mut h);
            }
            per.push((cpu() - t) / (group as f64 * audio));
        }
        if profile.is_some() {
            sampler::stop(&std::env::var("STAGE_PROFILE_OUT").unwrap());
        }
        let m = median(per);
        let hex: String = h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
        println!(
            "{name:12} | {m:.5} CPU s per audio s | {:7.1} x real time on one core | sha {hex}",
            1.0 / m
        );
    };
    // The fresh tree and engine of each `dst+dsf` pass alone (scan, listing, no read): subtract it.
    row("scan", &mut |h| {
        let tree = Tree::with_options(SourceDir::scan(image).unwrap(), Tuning::default(), Output::dsf_only());
        let n = tree.all_files().len();
        drop(Engine::new(1, 0).unwrap());
        h.update(n.to_le_bytes());
    });
    row("dst+dsf", &mut |h| {
        for f in read_area(image) {
            h.update(&f);
        }
    });
    row("pcm-fast", &mut |h| {
        for (c, d) in &decoded {
            convert(*c, d, Filter::Fast, h);
        }
    });
    row("pcm-precise", &mut |h| {
        for (c, d) in &decoded {
            convert(*c, d, Filter::Precise, h);
        }
    });
    row("copy", &mut |h| {
        let mut sum = 0u64;
        for f in &dsf {
            sum = f.iter().fold(sum, |s, &b| s.wrapping_add(u64::from(b)));
        }
        h.update(sum.to_le_bytes());
    });
}
