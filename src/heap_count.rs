// SPDX-License-Identifier: GPL-3.0-or-later

//! The soak's counting build only (feature `count-heap`, #1127), never a release's: an allocator
//! that counts the live heap by block size, in a table that another process can read.
//!
//! *Why:* the soak sees resident memory, which moves by whole MiB whatever the program holds. The
//! number of live blocks of each size shows a small thing kept per event within minutes, and
//! its size says where to look.
//!
//! The table is the file named by `SACDFS_HEAP_COUNTS`, mapped shared: `scripts/soak.py
//! --heap-counts` reads it at every sample. So sacdfs needs no thread, signal or request for it.
//! Layout, native byte order: [`MAGIC`], then for each of the [`CLASSES`] the live blocks and
//! the live bytes, 64 bits each.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::ptr;
use std::sync::atomic::{AtomicI64, AtomicPtr, AtomicU64, Ordering};

/// First 8 bytes of the file, written last: a table without them is not ready.
const MAGIC: u64 = 0x5341_4344_4845_4150;
/// Sizes up to this many bytes have a class for every 8 bytes.
const FINE: usize = 4096;
const FINE_CLASSES: usize = FINE / 8;
/// The fine classes, then one for each power of two above [`FINE`].
const CLASSES: usize = FINE_CLASSES + 52;

#[repr(C)]
struct Cell {
    blocks: AtomicI64,
    bytes: AtomicI64,
}

#[repr(C)]
struct Table {
    magic: AtomicU64,
    cells: [Cell; CLASSES],
}

/// Counts until [`share`] has mapped the file, and for good without one.
static LOCAL: Table = Table {
    magic: AtomicU64::new(0),
    cells: [const { Cell { blocks: AtomicI64::new(0), bytes: AtomicI64::new(0) } }; CLASSES],
};
/// The mapped table; null: [`LOCAL`] is in use.
static SHARED: AtomicPtr<Table> = AtomicPtr::new(ptr::null_mut());

/// The class of a block of `size` bytes: 0 for 1 to 8, 1 for 9 to 16, and so on up to [`FINE`];
/// then the powers of two, each class holding the sizes up to its own.
fn class(size: usize) -> usize {
    if size <= FINE {
        return size.saturating_sub(1) / 8;
    }
    let above = (usize::BITS - (size - 1).leading_zeros()) as usize; // 13 for 4097 to 8192
    (FINE_CLASSES + above - 13).min(CLASSES - 1)
}

#[allow(unsafe_code)]
fn count(size: usize, blocks: i64) {
    let shared = SHARED.load(Ordering::Acquire);
    // SAFETY: null, or the mapping made by `share`, which is as large as a `Table`, aligned to a
    // page and never unmapped; its fields are atomics.
    let table = unsafe { shared.as_ref() }.unwrap_or(&LOCAL);
    let cell = &table.cells[class(size)];
    cell.blocks.fetch_add(blocks, Ordering::Relaxed);
    cell.bytes.fetch_add(blocks * size as i64, Ordering::Relaxed);
}

/// The system allocator, counted.
#[derive(Debug)]
pub struct Counting;

// SAFETY: every call goes to `System` unchanged, and its answer comes back unchanged; counting
// neither allocates nor panics.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's promise is the one `System` asks for.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            count(layout.size(), 1);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as in `alloc`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            count(layout.size(), 1);
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: as in `alloc`; `p` came from `System`.
        unsafe { System.dealloc(p, layout) };
        count(layout.size(), -1);
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        // SAFETY: as in `dealloc`.
        let q = unsafe { System.realloc(p, layout, new) };
        if !q.is_null() {
            count(layout.size(), -1);
            count(new, 1);
        }
        q
    }
}

/// Moves the counts into the file named by `SACDFS_HEAP_COUNTS`, if it is set. Called first in
/// `main`, while the process has one thread.
#[allow(unsafe_code)]
pub fn share() -> io::Result<()> {
    let Some(path) = std::env::var_os("SACDFS_HEAP_COUNTS") else { return Ok(()) };
    let file = File::options().read(true).write(true).create(true).truncate(true).open(path)?;
    file.set_len(size_of::<Table>() as u64)?;
    // SAFETY: a new shared mapping of a file that was just made as long as a `Table`; checked below.
    let map = unsafe {
        libc::mmap(
            ptr::null_mut(),
            size_of::<Table>(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            file.as_raw_fd(),
            0,
        )
    };
    if map == libc::MAP_FAILED {
        return Err(io::Error::last_os_error());
    }
    let map = map.cast::<Table>();
    // SAFETY: mapped above, page-aligned, never unmapped; zeroes are a valid `Table` of atomics.
    let table = unsafe { &*map };
    // One thread, and nothing here allocates, so no count is lost between the copy and the switch.
    for (to, from) in table.cells.iter().zip(&LOCAL.cells) {
        to.blocks.store(from.blocks.load(Ordering::Relaxed), Ordering::Relaxed);
        to.bytes.store(from.bytes.load(Ordering::Relaxed), Ordering::Relaxed);
    }
    SHARED.store(map, Ordering::Release);
    table.magic.store(MAGIC, Ordering::Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_have_the_class_the_reader_expects() {
        // `heap_class_size` in scripts/soak.py is the reverse; scripts/test_soak.py has the same pairs.
        for (size, want) in
            [(0, 0), (1, 0), (8, 0), (9, 1), (82, 10), (4096, 511), (4097, 512), (8192, 512), (8193, 513)]
        {
            assert_eq!(class(size), want, "{size} bytes");
        }
        assert!(class(usize::MAX) < CLASSES);
    }

    /// A block kept is found in its class, and only while it is kept.
    #[test]
    fn a_kept_block_is_counted() {
        // A size nothing else in this test process uses.
        const SIZE: usize = 3999;
        let blocks = || LOCAL.cells[class(SIZE)].blocks.load(Ordering::Relaxed);
        let before = blocks();
        let kept: Vec<Vec<u8>> = (0..5).map(|_| Vec::with_capacity(SIZE)).collect();
        assert_eq!(blocks() - before, 5);
        drop(kept);
        assert_eq!(blocks(), before);
    }
}
