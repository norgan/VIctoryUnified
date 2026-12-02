//! PC-native memory, step 1: who writes each host copy of title memory
//! (`VICTORY_PC_MEMORY=1`; off by default, and then nothing here runs).
//!
//! The console has one memory: the CPU and the GPU read and write the same
//! bytes. Here a title buffer the card uses has a host copy ([`crate::shadow`]):
//! what the title's CPU writes goes up to it before a submission (a refresh),
//! and what shaders write comes back down into title memory after it (a
//! landing, [`crate::land`]), in case the CPU reads it. Both happen whether or
//! not the other side ever looks.
//!
//! A PC-native memory keeps each resource where its user is: one only the GPU
//! writes stays in the card's memory and comes down only when the CPU asks for
//! it; one only the CPU writes goes straight to where the card reads it. What
//! decides that is ownership, which this step records, per copy, and counts
//! with the bytes that move:
//!
//! - **CPU-written**: a refresh after the copy's first found bytes the title
//!   changed (write watching, or the guards). Memory that is not write-watched
//!   is copied whole at every refresh and counts as CPU-written: it cannot be
//!   told otherwise.
//! - **GPU-written**: shaders were declared to write it (`Shadow::gpu_writes`)
//!   or a landing put bytes from it into title memory.
//!
//! Per frame the line says how many copies (and bytes of title memory) are
//! CPU-only, GPU-only, both or neither so far, and how the refreshed and the
//! landed bytes divide between them. The bytes landed from GPU-only copies are
//! what demand-driven read-backs could leave on the card; the bytes refreshed
//! into CPU-only copies are what direct writes to card memory could take
//! without a CPU side. A copy's class can only grow (neither, then CPU or GPU,
//! then both), so "GPU-only so far" may still become shared: the census tells
//! the size of the prize, not that a transfer may be skipped. Nothing is
//! skipped in this step; the memory path is the existing one.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

/// Whether the PC-native memory steps are on (`VICTORY_PC_MEMORY=1`).
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PC_MEMORY").is_some_and(|v| v == "1"))
}

const CPU: u8 = 1;
const GPU: u8 = 2;
/// Classes, by the bits: neither, CPU only, GPU only, both.
const CLASSES: usize = 4;

/// Live copies of each class, and their bytes of title memory.
static COPIES: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static BYTES: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
/// Since the last line: bytes refreshed into, and landed from, copies of each
/// class (the class after the event).
static REFRESHED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static LANDED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];

/// A copy's owners so far, kept in the copy.
#[derive(Default)]
pub(crate) struct Owner {
    bits: AtomicU8,
    refreshes: AtomicU64,
    /// Submissions prepared when the copy was made ([`submission_prepared`]).
    born: AtomicU64,
}

/// Submissions prepared so far (`crate::host`, when a submission decides
/// whether to settle the flights in the air).
static PREPARED: AtomicU64 = AtomicU64::new(0);

/// A submission is being prepared: its number (from 1).
pub(crate) fn submission_prepared() -> u64 {
    PREPARED.fetch_add(1, Relaxed) + 1
}

impl Owner {
    /// Submissions prepared when the copy was made: no submission up to that
    /// one can name it.
    pub(crate) fn born(&self) -> u64 {
        self.born.load(Relaxed)
    }

    /// A copy of `len` bytes of title memory was made.
    pub(crate) fn made(&self, len: u64) {
        self.born.store(PREPARED.load(Relaxed), Relaxed);
        if on() {
            COPIES[0].fetch_add(1, Relaxed);
            BYTES[0].fetch_add(len, Relaxed);
        }
    }

    /// The copy is not counted after all (in place: not a copy), right after
    /// [`Owner::made`].
    pub(crate) fn unmade(&self, len: u64) {
        if on() {
            let class = usize::from(self.bits.load(Relaxed));
            COPIES[class].fetch_sub(1, Relaxed);
            BYTES[class].fetch_sub(len, Relaxed);
        }
    }

    /// The copy is let go.
    pub(crate) fn gone(&self, len: u64) {
        self.unmade(len);
    }

    /// Adds `bit`; moves the copy's count to its new class. The class after.
    fn mark(&self, bit: u8, len: u64) -> usize {
        let was = self.bits.fetch_or(bit, Relaxed);
        let now = was | bit;
        if was != now {
            COPIES[usize::from(was)].fetch_sub(1, Relaxed);
            BYTES[usize::from(was)].fetch_sub(len, Relaxed);
            COPIES[usize::from(now)].fetch_add(1, Relaxed);
            BYTES[usize::from(now)].fetch_add(len, Relaxed);
        }
        usize::from(now)
    }

    /// A refresh copied `bytes` the title had changed (the first refresh fills
    /// the copy: not counted as a CPU write).
    pub(crate) fn refreshed(&self, len: u64, bytes: u64) {
        if !on() {
            return;
        }
        let first = self.refreshes.fetch_add(1, Relaxed) == 0;
        let class = if bytes > 0 && !first { self.mark(CPU, len) } else { usize::from(self.bits.load(Relaxed)) };
        REFRESHED[class].fetch_add(bytes, Relaxed);
    }

    /// Shaders were declared to write the copy.
    pub(crate) fn declared_written(&self, len: u64) {
        if on() {
            self.mark(GPU, len);
        }
    }

    /// A landing put `bytes` of the copy into title memory.
    pub(crate) fn landed(&self, len: u64, bytes: u64) {
        if on() && bytes > 0 {
            let class = self.mark(GPU, len);
            LANDED[class].fetch_add(bytes, Relaxed);
        }
    }
}

// --- Step 2: title buffers shaders cannot write, in card memory the CPU writes.
//
// The census (docs/pc-memory.md) found the moving frames' extra refresh in
// copies only the CPU writes, and the card 87-98% busy in steady play. A title
// buffer made without unordered access cannot be written by shaders: whatever
// the census would say of it later, it is CPU-only from the start. Where its
// copy would otherwise have one side, in the PC's memory (too small for a
// copy on the card, or the card copies at their most), the card read it over
// the bus at every use; here that one side is a `D3D12_HEAP_TYPE_GPU_UPLOAD`
// buffer (Resizable BAR), which the CPU's refresh writes as it wrote the PC's
// memory and shaders read in the card's own memory. Same bytes, same moments:
// the CPU only ever writes it (`Shadow::copy`), so the slow way back over the
// bus is never taken. The way of `VICTORY_WINDOWS_BAR_MB` for windows, which
// measured 36 -> 32 ms a frame there.

/// Whether step 2 is on: with `VICTORY_PC_MEMORY=1`, unless
/// `VICTORY_PC_MEMORY_BAR_MB=0`.
pub(crate) fn bar_copies() -> bool {
    on() && bar_most() > 0
}

/// The most bytes of such copies at once (`VICTORY_PC_MEMORY_BAR_MB`, 2048:
/// with step 2c the copies of the CPU-only bulk come here, about 2.3 GB, out
/// of the card copies' own room; a fifth of the card's budget stays free
/// either way).
fn bar_most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_PC_MEMORY_BAR_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(2048) << 20
    })
}

/// Copies of step 2 alive (bytes, count); since the last line: refreshed and
/// landed bytes, refusals (count, bytes).
static BAR_LIVE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BAR_REFRESHED: AtomicU64 = AtomicU64::new(0);
static BAR_LANDED: AtomicU64 = AtomicU64::new(0);
static BAR_REFUSED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Takes room for a copy of `size` bytes; false at the most.
pub(crate) fn bar_take(size: u64) -> bool {
    if BAR_LIVE[0].fetch_add(size, Relaxed) + size > bar_most() {
        BAR_LIVE[0].fetch_sub(size, Relaxed);
        bar_refused(size);
        return false;
    }
    BAR_LIVE[1].fetch_add(1, Relaxed);
    true
}

/// Gives back the room of a copy of `size` bytes.
pub(crate) fn bar_gone(size: u64) {
    BAR_LIVE[0].fetch_sub(size, Relaxed);
    BAR_LIVE[1].fetch_sub(1, Relaxed);
}

/// A buffer that could have had such a copy did not (budget, most, or host).
pub(crate) fn bar_refused(size: u64) {
    BAR_REFUSED[0].fetch_add(1, Relaxed);
    BAR_REFUSED[1].fetch_add(size, Relaxed);
}

/// A refresh wrote `bytes` into such a copy.
pub(crate) fn bar_refreshed(bytes: u64) {
    BAR_REFRESHED.fetch_add(bytes, Relaxed);
}

/// A landing read `bytes` of such a copy back over the bus: shaders wrote a
/// buffer made without unordered access (by the card's own steps or a view by
/// address). Right, but slow; said in the line.
pub(crate) fn bar_landed(bytes: u64) {
    BAR_LANDED.fetch_add(bytes, Relaxed);
}

// --- Step 2b: such buffers before two-sided card copies.
//
// With card copies on, every title buffer had one (sizes round up to 64 KiB,
// the least a card copy takes), so step 2 found nothing to place (test of
// 2026-11-29). The CPU-only bytes are in two-sided card copies: a refresh
// writes the CPU's side, and the changed runs go up with each submission as
// its own (`VICTORY_SEND_OWN`), as tens of thousands of small copies and
// scatters on the card. Those sends exist for one thing: the title's own buffer
// copies, which we do on the CPU when a submission is prepared, may write a
// buffer submissions in the air still read; each submission's bytes keep the
// order. The title's CPU otherwise does not write what the card still reads.
//
// So a buffer shaders cannot write, whose memory no title buffer copy has
// written so far, goes to card memory the CPU writes (one side, as in step 2)
// before a card copy is looked for. Title copies mark the 64 KiB blocks they
// write; a buffer filled by a copy before its first use (an upload, then
// draws) is marked by then and keeps its two-sided copy. A title copy into a
// step-2b copy afterwards is what the sends were for: such a copy is as every
// one-sided copy is today (the existing rule, `shadow::card_all`), and its
// bytes are counted in the line ("copied into after placement"), for the step
// that waits there if they are not zero. `VICTORY_PC_MEMORY_BAR_FIRST=0`:
// step 2 alone.

/// Whether step 2b is on (with step 2; `VICTORY_PC_MEMORY_BAR_FIRST`, on).
pub(crate) fn bar_first() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    bar_copies() && *ON.get_or_init(|| std::env::var_os("VICTORY_PC_MEMORY_BAR_FIRST").is_none_or(|v| v != "0"))
}

/// Blocks of 64 KiB of title memory below this address are marked; above it a
/// block counts as written (never placed by step 2b).
const MARKED_BELOW: usize = 1 << 40;
const BLOCK_SHIFT: u32 = 16;
const MARK_WORDS: usize = (MARKED_BELOW >> BLOCK_SHIFT) / 64;

/// One bit per 64 KiB block: written by a title buffer copy; and covered by a
/// step-2b copy (set when one is placed, left set when it goes: a stale bit
/// only costs a lookup).
fn marks(which: usize) -> &'static [AtomicU64] {
    static MARKS: [std::sync::OnceLock<Box<[AtomicU64]>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    MARKS[which].get_or_init(|| (0..MARK_WORDS).map(|_| AtomicU64::new(0)).collect())
}
const WRITTEN: usize = 0;
const PLACED: usize = 1;

fn blocks(at: usize, len: usize) -> std::ops::Range<usize> {
    (at >> BLOCK_SHIFT)..((at + len.max(1) - 1) >> BLOCK_SHIFT) + 1
}

fn set(which: usize, at: usize, len: usize) {
    let m = marks(which);
    for b in blocks(at, len) {
        if let Some(w) = m.get(b / 64) {
            w.fetch_or(1 << (b % 64), Relaxed);
        }
    }
}

fn any(which: usize, at: usize, len: usize) -> bool {
    if at.saturating_add(len) > MARKED_BELOW {
        return true;
    }
    let m = marks(which);
    blocks(at, len).any(|b| m[b / 64].load(Relaxed) & (1 << (b % 64)) != 0)
}

/// A title buffer copy writes `[at, at + len)` of title memory: marked.
/// Returns whether the caller is to look for a step-2 or 2b copy there.
pub(crate) fn title_copied(at: usize, len: usize) -> bool {
    if !bar_copies() || len == 0 {
        return false;
    }
    if bar_first() {
        set(WRITTEN, at, len);
    }
    true
}

/// Whether a copy of step 2 or 2b may hold `[at, at + len)` (a quick look
/// before the map of title buffers).
pub(crate) fn bar_may_hold(at: usize, len: usize) -> bool {
    bar_copies() && BAR_LIVE[1].load(Relaxed) > 0 && any(PLACED, at, len)
}

/// A copy of step 2 or 2b holds `[at, at + len)`.
pub(crate) fn bar_holds(at: usize, len: usize) {
    if at.saturating_add(len) <= MARKED_BELOW {
        set(PLACED, at, len);
    }
}

/// Whether a title buffer copy wrote any of `[at, at + len)` so far.
pub(crate) fn title_written(at: usize, len: usize) -> bool {
    any(WRITTEN, at, len)
}

/// A step-2b copy holds `[at, at + len)`.
pub(crate) fn bar_placed(at: usize, len: usize, copied: bool) {
    bar_holds(at, len);
    BAR_FIRST.fetch_add(1, Relaxed);
    if copied {
        BAR_COPIED.fetch_add(1, Relaxed);
    }
}

// --- Step 2c: buffers title copies wrote too.
//
// The bulk of the CPU-only data (about 2.3 GB in the test of 2026-11-29) is in
// buffers the title fills with its own buffer copies (uploads): step 2b's marks
// kept them in two-sided card copies, as a title copy into a one-sided copy
// would have been done on the CPU, under submissions that still read it. Since
// 2b's fix such a copy is done on the card at its place in the list, whatever
// its length (`place.rs`), and one a list could not place settles the flights
// first (`host.rs` `late_blocked`): the marks are not needed for order. So
// such buffers go to card memory the CPU writes as well
// (`VICTORY_PC_MEMORY_BAR_COPIED`, on with step 2b; `0`: 2b's marks again).
// What it costs: a title copy into such a copy is a declared GPU write, and
// its landing compares the copy's bytes, read back over the bus (the step 2b
// line's "on the card at their place").

/// Whether step 2c is on.
pub(crate) fn bar_copied() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    bar_first() && *ON.get_or_init(|| std::env::var_os("VICTORY_PC_MEMORY_BAR_COPIED").is_none_or(|v| v != "0"))
}

/// Of the step-2b copies, those placed by step 2c.
static BAR_COPIED: AtomicU64 = AtomicU64::new(0);

/// Step-2b copies placed so far; since the last line, bytes title copies
/// wrote into copies of step 2 or 2b: on the card at their place, in order
/// (`[0]`), and on the CPU (`[1]`, each in a submission that settled the
/// flights in the air first); and those settles.
static BAR_FIRST: AtomicU64 = AtomicU64::new(0);
static BAR_COPIED_INTO: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static BAR_SETTLES: AtomicU64 = AtomicU64::new(0);

/// A title buffer copy wrote `bytes` into a copy of step 2 or 2b, on the
/// card (`placed`) or on the CPU.
pub(crate) fn bar_copied_into(bytes: u64, placed: bool) {
    BAR_COPIED_INTO[usize::from(!placed)].fetch_add(bytes, Relaxed);
}

/// A submission settled the flights in the air before a title copy on the
/// CPU into such a copy.
pub(crate) fn bar_settled() {
    BAR_SETTLES.fetch_add(1, Relaxed);
}

/// The ownership line, with the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    if bar_copies() {
        let mb = |b: u64| b as f64 / (1u64 << 20) as f64;
        tracing::info!(
            "PC memory, step 2: title buffers shaders cannot write in card memory the CPU writes (VICTORY_PC_MEMORY_BAR_MB={}): \
             {} copies, {:.0} MB; per frame {:.1} MB refreshed into them, {:.2} MB landed from them (should be 0: it is read back \
             over the bus); {} buffers turned down so far ({:.0} MB: the card's budget or the most)",
            bar_most() >> 20,
            BAR_LIVE[1].load(Relaxed),
            mb(BAR_LIVE[0].load(Relaxed)),
            mb(BAR_REFRESHED.swap(0, Relaxed)) / frames,
            mb(BAR_LANDED.swap(0, Relaxed)) / frames,
            BAR_REFUSED[0].load(Relaxed),
            mb(BAR_REFUSED[1].load(Relaxed)),
        );
        tracing::info!(
            "PC memory, step 2b (VICTORY_PC_MEMORY_BAR_FIRST={}, step 2c VICTORY_PC_MEMORY_BAR_COPIED={}): {} of those placed \
             before a card copy so far ({} of them filled by title copies: step 2c); per frame, the \
             title's buffer copies into such copies: {:.3} MB on the card at their place (in order), {:.3} MB on the CPU, \
             {:.2} settles of the flights in the air for those (each a wait: should stay near 0)",
            u8::from(bar_first()),
            u8::from(bar_copied()),
            BAR_FIRST.load(Relaxed),
            BAR_COPIED.load(Relaxed),
            mb(BAR_COPIED_INTO[0].swap(0, Relaxed)) / frames,
            mb(BAR_COPIED_INTO[1].swap(0, Relaxed)) / frames,
            BAR_SETTLES.swap(0, Relaxed) as f64 / frames,
        );
    }
    let mb = |b: u64| b as f64 / (1u64 << 20) as f64;
    let n = |i: usize| COPIES[i].load(Relaxed);
    let b = |i: usize| mb(BYTES[i].load(Relaxed));
    let per = |a: &[AtomicU64; CLASSES], i: usize| mb(a[i].swap(0, Relaxed)) / frames;
    let r = [0, 1, 2, 3].map(|i| per(&REFRESHED, i));
    let l = [0, 1, 2, 3].map(|i| per(&LANDED, i));
    tracing::info!(
        "PC memory, ownership so far (VICTORY_PC_MEMORY=1): host copies CPU-only {} ({:.0} MB), GPU-only {} ({:.0} MB), \
         both {} ({:.0} MB), neither yet {} ({:.0} MB); per frame refreshed {:.1} MB into CPU-only copies, {:.1} into shared, \
         {:.1} into others; landed {:.1} MB from GPU-only copies (what demand-driven read-backs could keep on the card), \
         {:.1} from shared",
        n(1), b(1), n(2), b(2), n(3), b(3), n(0), b(0),
        r[1], r[3], r[0] + r[2], l[2], l[3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Marks cover every 64 KiB block a range touches, and nothing else.
    #[test]
    fn marks_cover_the_blocks_a_range_touches() {
        let at = 0x7_0000_0000usize + 0xFFF0;
        set(WRITTEN, at, 0x20); // the last 16 bytes of one block, the first of the next
        assert!(any(WRITTEN, at - 0x8000, 0x10));
        assert!(any(WRITTEN, at + 0x20, 0x10));
        assert!(!any(WRITTEN, at + 0x1_0010, 0x10), "two blocks on");
        assert!(!any(WRITTEN, at - 0x2_0000, 0x1_0000), "the block before");
        assert!(any(WRITTEN, MARKED_BELOW - 0x10, 0x20), "past the marks: taken as written");
        assert_eq!(blocks(0x1_0000, 0x1_0000), 1..2);
        assert_eq!(blocks(0x1_0000, 0x1_0001), 1..3);
    }

    /// Room is taken up to the most and given back.
    #[test]
    fn bar_room_stops_at_the_most_and_comes_back() {
        let most = bar_most();
        assert_eq!(most, 2048 << 20, "VICTORY_PC_MEMORY_BAR_MB is not set in tests");
        let half = most / 2;
        assert!(bar_take(half));
        assert!(bar_take(half));
        assert!(!bar_take(1 << 16), "over the most");
        bar_gone(half);
        assert!(bar_take(1 << 16));
        bar_gone(1 << 16);
        bar_gone(half);
        assert_eq!(BAR_LIVE[0].load(Relaxed), 0);
    }

    /// Classes only grow, and a copy's count moves with it.
    #[test]
    fn a_copy_moves_from_class_to_class_and_back_out() {
        let len = 1 << 20;
        let copies = || [0, 1, 2, 3].map(|i| COPIES[i].load(Relaxed));
        // `on()` is off in tests: drive the counts by hand.
        let o = Owner::default();
        COPIES[0].fetch_add(1, Relaxed);
        BYTES[0].fetch_add(len, Relaxed);
        let before = copies();
        assert_eq!(o.mark(GPU, len), 2);
        assert_eq!(o.mark(GPU, len), 2);
        let mid = copies();
        assert_eq!((mid[0] + 1, mid[2]), (before[0], before[2] + 1));
        assert_eq!(o.mark(CPU, len), 3);
        let after = copies();
        assert_eq!((after[2] + 1, after[3]), (mid[2], mid[3] + 1));
        COPIES[3].fetch_sub(1, Relaxed);
        BYTES[3].fetch_sub(len, Relaxed);
    }
}
