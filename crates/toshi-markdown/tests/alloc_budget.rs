//! Deterministic allocation-count guard for the markdown renderer.
//!
//! This standalone integration binary wraps `std::alloc::System` in a counting
//! `#[global_allocator]` so the test can pin exact allocation-call and byte counts for a
//! fixed-seed multi-block markdown corpus (prose + fenced code + table), for both a full
//! `render()` and an incremental `StreamingMarkdownCache::render_append()` over 20-byte chunks.
//! Counting is armed only inside a scoped guard on the test thread, so the test harness and
//! allocator bookkeeping outside the measured render never leak into the numbers.
//!
//! Ceilings are set at 1.5x the measured counts (generous against compiler/inlining drift, but
//! real enough to catch an allocation hot-loop regression), and streaming a 4x corpus must stay
//! under 6x the 1x allocation call count (linear is 4x, quadratic is 16x).
//!
//! The baseline the ceilings derive from (debug profile, x86_64 Linux; 16-block corpus is ~5.9 KiB,
//! 64-block 4x corpus is ~23.5 KiB):
//! - full render: 4,817 alloc + 759 realloc = 5,576 calls, 1,524,785 bytes
//!   (ceilings: 8,364 calls, 2,287,177 bytes = 1.5x)
//! - streaming 1x over 20-byte chunks: 19,020 alloc + 3,260 realloc = 22,280 calls,
//!   6,493,977 bytes (ceilings: 33,420 calls, 9,740,965 bytes = 1.5x)
//! - streaming 4x over 20-byte chunks: 78,361 alloc + 13,365 realloc = 91,726 calls,
//!   33,931,972 bytes (4.12x the 1x call count, under the 6x linear-scaling cap)

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use toshi_markdown::{StreamingMarkdownCache, render};

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.with(Cell::get) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNTING.with(Cell::get) {
            ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.with(Cell::get) {
            REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AllocStats {
    alloc_calls: usize,
    realloc_calls: usize,
    bytes: usize,
}

impl AllocStats {
    fn snapshot() -> Self {
        Self {
            alloc_calls: ALLOC_CALLS.load(Ordering::Relaxed),
            realloc_calls: REALLOC_CALLS.load(Ordering::Relaxed),
            bytes: ALLOC_BYTES.load(Ordering::Relaxed),
        }
    }

    fn calls(self) -> usize {
        self.alloc_calls + self.realloc_calls
    }

    fn delta(self, base: Self) -> Self {
        Self {
            alloc_calls: self.alloc_calls - base.alloc_calls,
            realloc_calls: self.realloc_calls - base.realloc_calls,
            bytes: self.bytes - base.bytes,
        }
    }
}

struct CountGuard {
    base: AllocStats,
}

impl CountGuard {
    fn start() -> Self {
        let base = AllocStats::snapshot();
        COUNTING.with(|flag| flag.set(true));
        Self { base }
    }

    fn finish(self) -> AllocStats {
        COUNTING.with(|flag| flag.set(false));
        AllocStats::snapshot().delta(self.base)
    }
}

impl Drop for CountGuard {
    fn drop(&mut self) {
        COUNTING.with(|flag| flag.set(false));
    }
}

fn measure<T>(run: impl FnOnce() -> T) -> (AllocStats, T) {
    let guard = CountGuard::start();
    let out = run();
    (guard.finish(), out)
}

/// A fixed-seed corpus of prose paragraphs, fenced code blocks and pipe tables.
fn corpus(seed: u64, blocks: usize) -> String {
    let mut state = seed;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize
    };
    let mut doc = String::from("# Deterministic markdown corpus\n\n");
    for index in 0..blocks {
        let pick = next() % 5;
        let words = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"];
        doc.push_str(&format!(
            "## Section {index}\n\nParagraph {index} has {} and `inline` **bold** text with a [link](https://example.org/{index}).\n\n",
            words[pick]
        ));
        doc.push_str("```rust\n");
        for line in 0..4 {
            doc.push_str(&format!(
                "let row{index}_{line}: usize = mapping[{line}]:; // ts-like ]: inside fence\n"
            ));
        }
        doc.push_str("```\n\n");
        doc.push_str("| key | value | notes |\n| --- | --- | --- |\n");
        for row in 0..3 {
            doc.push_str(&format!("| {index}-{row} | {} | sparse |\n", next() % 1000));
        }
        doc.push('\n');
    }
    doc
}

fn render_once(doc: &str) -> AllocStats {
    let (stats, lines) = measure(|| render(doc, 72));
    assert!(!lines.is_empty());
    stats
}

fn stream_once(doc: &str) -> AllocStats {
    let chunks: Vec<String> = doc
        .as_bytes()
        .chunks(20)
        .map(|chunk| std::str::from_utf8(chunk).expect("ascii corpus").to_owned())
        .collect();
    let (stats, last_len) = measure(|| {
        let mut cache = StreamingMarkdownCache::new();
        let mut acc = String::new();
        let mut last_len = 0;
        for chunk in &chunks {
            acc.push_str(chunk);
            last_len = cache.render_append(&acc, 72).len();
        }
        last_len
    });
    assert!(last_len > 0);
    stats
}

#[test]
fn markdown_allocation_counts_are_bounded_deterministic_and_linear() {
    let small = corpus(0x5eed_1234, 16);
    let large = corpus(0x5eed_1234, 64);
    assert!(
        large.len() >= small.len() * 4 - 64,
        "4x corpus must be ~4x bytes"
    );
    assert!(
        small.len() > 4 * 1024,
        "corpus must exercise multi-block markdown"
    );

    let render_stats = render_once(&small);
    let render_again = render_once(&small);
    assert_eq!(
        render_stats, render_again,
        "full render allocation counts must be deterministic"
    );

    let stream_small = stream_once(&small);
    let stream_small_again = stream_once(&small);
    assert_eq!(
        stream_small, stream_small_again,
        "streaming allocation counts must be deterministic"
    );

    let stream_large = stream_once(&large);

    eprintln!(
        "alloc_budget: render={render_stats:?} stream1x={stream_small:?} stream4x={stream_large:?}"
    );

    // Ceilings are 1.5x the measured counts (see module docs).
    const RENDER_CALL_CEILING: usize = 8_364;
    const RENDER_BYTE_CEILING: usize = 2_287_177;
    const STREAM_1X_CALL_CEILING: usize = 33_420;
    const STREAM_1X_BYTE_CEILING: usize = 9_740_965;
    assert!(
        render_stats.calls() <= RENDER_CALL_CEILING,
        "full render allocated {} calls (ceiling {RENDER_CALL_CEILING}, measured baseline 5,576 = 1.5x)",
        render_stats.calls()
    );
    assert!(
        render_stats.bytes <= RENDER_BYTE_CEILING,
        "full render allocated {} bytes (ceiling {RENDER_BYTE_CEILING}, measured baseline 1,524,785 = 1.5x)",
        render_stats.bytes
    );
    assert!(
        stream_small.calls() <= STREAM_1X_CALL_CEILING,
        "streaming 1x allocated {} calls (ceiling {STREAM_1X_CALL_CEILING}, measured baseline 22,280 = 1.5x)",
        stream_small.calls()
    );
    assert!(
        stream_small.bytes <= STREAM_1X_BYTE_CEILING,
        "streaming 1x allocated {} bytes (ceiling {STREAM_1X_BYTE_CEILING}, measured baseline 6,493,977 = 1.5x)",
        stream_small.bytes
    );

    let call_ratio = stream_large.calls() as f64 / stream_small.calls().max(1) as f64;
    let byte_ratio = stream_large.bytes as f64 / stream_small.bytes.max(1) as f64;
    eprintln!(
        "alloc_budget: streaming 4x/1x call ratio = {call_ratio:.2}, byte ratio = {byte_ratio:.2}"
    );
    assert!(
        call_ratio < 6.0,
        "streaming 4x corpus allocated {:.2}x the calls of 1x ({} vs {}, linear is 4x)",
        call_ratio,
        stream_large.calls(),
        stream_small.calls()
    );
    assert!(
        byte_ratio < 6.0,
        "streaming 4x corpus allocated {:.2}x the bytes of 1x ({} vs {}, linear is 4x)",
        byte_ratio,
        stream_large.bytes,
        stream_small.bytes
    );
}
