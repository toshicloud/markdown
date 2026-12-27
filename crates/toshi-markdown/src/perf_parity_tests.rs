//! Deterministic streaming-markdown parity fixtures and timing probes.
//!
//! Two independent fixtures:
//! - a pure 38+ KiB fenced code block full of TS/Python/Rust `]:` patterns with zero real
//!   CommonMark section 4.7 definitions before it, so none of them may be taken for one;
//! - a CommonMark section 4.7 link-reference definition suite (blockquotes, lists, multiline and
//!   escaped labels, split `]:` boundaries, closer + definition in one chunk, valid EOF).
//!
//! Both assert exact line-by-line parity between incremental `render_append` and full `render`
//! across chunk boundaries, palette changes and width changes. The ignored timing probe streams
//! the pure fenced fixture.

use std::time::Instant;

use super::{StreamingMarkdownCache, render, render_with_palette};
use crate::test_palettes::{Preset, palette_for};

fn pure_fence_fixture() -> String {
    let mut doc = String::new();
    doc.push_str("# Streaming markdown pure fence fixture\n\n");
    // Deliberately no real link-reference definitions (or even `]:` prose candidates) before
    // the fence: the fence body below must look like definitions on its own.
    doc.push_str("Intro prose with no definitions before the code block.\n\n");
    doc.push_str("```text\n");
    for index in 0..180 {
        doc.push_str(&format!(
            "// ts {index:04}\ntype Row{index:04} = {{ [k: string]: T }}; const xs: T = xs[1]:; const y = [1]:;\n"
        ));
    }
    for index in 0..180 {
        doc.push_str(&format!(
            "// py {index:04}\nrow = mapping[items[1:]:]; labels: dict[str, int] = {{\"k\": values[1:]:}};\n"
        ));
    }
    for index in 0..180 {
        doc.push_str(&format!(
            "// rs {index:04}\nlet row{index:04} = &xs[1..]; let y = xs[1]:; let z = [1]:;\n"
        ));
    }
    doc.push_str("```\n\n");
    doc.push_str("Final prose with an inline `]:` marker and no real definitions.\n");
    doc
}

fn link_ref_fixture() -> String {
    let mut doc = String::new();
    doc.push_str("# Streaming markdown link-reference fixture\n\n");
    doc.push_str(
        "Intro references [docs][ref], [quoted][qref], [listed][lref], [escaped][Foo*bar\\]] and [multi line].\n\n",
    );
    // Real CommonMark section 4.7 definitions in several container/whitespace shapes.
    doc.push_str("> [qref]: https://example.org/quoted \"Quoted title\"\n\n");
    doc.push_str("- [lref]: https://example.org/listed\n\n");
    doc.push_str("[ref]: https://example.org/ref\n  \"Ref title\"\n\n");
    doc.push_str("[Foo*bar\\]]:my_(url) 'title (with parens)'\n\n");
    doc.push_str("[multi\nline]: https://example.org/multi \"Multi-line label\"\n\n");
    doc.push_str("Middle prose with [docs][ref] and an inline `]:` marker.\n\n");
    doc.push_str("[late-ref]: https://example.org/late \"Late title\"\n\n");
    doc.push_str(
        "Final paragraph referencing [quoted][qref], [listed][lref], [escaped][Foo*bar\\]], [multi line] and [late][late-ref].\n",
    );
    doc
}

fn boundaries(doc: &str, step: usize, markers: &[&str]) -> Vec<usize> {
    let mut points = vec![0usize, doc.len()];
    let mut at = step;
    while at < doc.len() {
        points.push(at);
        at += step;
    }
    for marker in markers {
        // A couple of occurrences per marker keep the fixture fast while splitting each marker
        // at byte, mid-token and post-token boundaries.
        for (pos, _) in doc.match_indices(marker).take(2) {
            for delta in 0..=marker.len() + 1 {
                let point = pos + delta;
                if point > 0 && point < doc.len() {
                    points.push(point);
                }
            }
        }
    }
    points.sort_unstable();
    points.dedup();
    points
}

#[test]
fn pure_fenced_definition_like_patterns_stream_with_full_render_parity() {
    let doc = pure_fence_fixture();
    assert!(
        (38 * 1024..=100 * 1024).contains(&doc.len()),
        "pure fence fixture must be 38-100 KiB, got {} bytes",
        doc.len()
    );
    let fence_start = doc.find("```").expect("opening fence");
    let fence_end = doc.find("```\n\n").expect("closing fence");
    let before = &doc[..fence_start];
    assert!(
        !before.contains("]:"),
        "pure fence fixture must have zero ]: before the fence: {before:?}"
    );
    let first_pattern = doc.find("]:").expect("fenced ]: pattern");
    assert!(
        first_pattern > fence_start && first_pattern < fence_end,
        "first ]: must live inside the fence"
    );
    let width = 72;
    let markers = [
        "```text",
        "xs[1]:",
        "const y = [1]:",
        "items[1:]:",
        "values[1:]:",
        "xs[1..]; let y = xs[1]:",
        "```\n\n",
    ];
    let points = boundaries(&doc, 1024, &markers);
    let mut cache = StreamingMarkdownCache::new();
    let started = Instant::now();
    for &end in &points {
        let prefix = &doc[..end];
        let got = cache.render_append(prefix, width);
        let expected = render(prefix, width);
        assert_eq!(
            got,
            expected.as_slice(),
            "pure fence mismatch at byte {end}"
        );
    }
    let final_lines = cache.render_append(&doc, width).to_vec();
    assert_eq!(final_lines, render(&doc, width));
    let elapsed = started.elapsed();
    eprintln!(
        "perf_parity markdown pure fence: {} bytes, {} split points in {:.2} ms",
        doc.len(),
        points.len(),
        elapsed.as_secs_f64() * 1000.0
    );
}

#[test]
fn link_reference_definition_streaming_parity_across_chunk_boundaries() {
    let doc = link_ref_fixture();
    let width = 72;
    let markers = [
        "[qref]:",
        "[lref]:",
        "[ref]:",
        "[Foo*bar\\]]:",
        "[multi\nline]:",
        "[late-ref]:",
        "[docs][ref]",
        "[late][late-ref]",
    ];
    let points = boundaries(&doc, 64, &markers);
    let mut cache = StreamingMarkdownCache::new();
    for &end in &points {
        let prefix = &doc[..end];
        let got = cache.render_append(prefix, width);
        let expected = render(prefix, width);
        assert_eq!(got, expected.as_slice(), "ref-def mismatch at byte {end}");
    }
    let final_lines = cache.render_append(&doc, width).to_vec();
    assert_eq!(final_lines, render(&doc, width));
    let rendered = final_lines
        .iter()
        .map(|line| line.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !rendered.contains("[docs][ref]"),
        "real [ref] must resolve: {rendered}"
    );
    assert!(
        !rendered.contains("[quoted][qref]"),
        "blockquote definition must resolve"
    );
    assert!(
        !rendered.contains("[listed][lref]"),
        "list definition must resolve"
    );
    assert!(
        !rendered.contains("[escaped][Foo*bar\\]]"),
        "escaped label must resolve"
    );
    assert!(
        !rendered.contains("[multi line]"),
        "multiline label must resolve"
    );
    assert!(
        !rendered.contains("[late][late-ref]"),
        "late definition must resolve"
    );
}

#[test]
fn closer_and_definition_in_one_chunk_at_valid_eof_match_full_render() {
    let doc =
        "Read [late].\n\n```rust\nfn x() {}\n```\n[late]: https://example.org/late \"Late\"\n";
    let closer = doc.find("```\n[late]").expect("closing fence");
    let def = doc.find("[late]:").expect("definition");
    let variants: [Vec<&str>; 4] = [
        // closer and definition arrive in the same final chunk
        vec![&doc[..closer], &doc[closer..]],
        // closer, newline and definition split into several chunks
        vec![
            &doc[..closer],
            "```",
            "\n",
            "[late]: https://example.org/late",
            " \"Late\"\n",
        ],
        // split the definition marker itself across chunk boundaries
        vec![&doc[..def], "[", "late]", ":", &doc[def + 7..]],
        // whole document in one append
        vec![doc],
    ];
    let expected = render(doc, 60);
    for (variant, chunks) in variants.iter().enumerate() {
        let mut cache = StreamingMarkdownCache::new();
        let mut acc = String::new();
        let mut last = Vec::new();
        for chunk in chunks {
            acc.push_str(chunk);
            last = cache.render_append(&acc, 60).to_vec();
        }
        assert_eq!(acc, doc, "variant {variant}: chunks must cover doc");
        assert_eq!(last, expected, "variant {variant}: EOF parity mismatch");
    }
}

#[test]
fn palette_change_and_width_resize_invalidate_cache_to_full_render_parity() {
    let doc = link_ref_fixture();
    let mut cache = StreamingMarkdownCache::new();
    assert_eq!(cache.render_append(&doc, 72), render(&doc, 72).as_slice());

    let light = palette_for(Preset::Light);
    cache.set_palette(&light);
    assert_eq!(
        cache.render_append(&doc, 72),
        render_with_palette(&doc, 72, &light).as_slice(),
        "light palette parity"
    );

    let dark = palette_for(Preset::Dark);
    cache.set_palette(&dark);
    // Incremental appends after a palette change must also match the themed full render.
    let split = doc.len() / 2;
    assert_eq!(
        cache.render_append(&doc[..split], 72),
        render_with_palette(&doc[..split], 72, &dark).as_slice(),
        "dark palette mid-stream parity"
    );
    assert_eq!(
        cache.render_append(&doc, 72),
        render_with_palette(&doc, 72, &dark).as_slice(),
        "dark palette final parity"
    );

    assert_eq!(
        cache.render_append(&doc, 37),
        render_with_palette(&doc, 37, &dark).as_slice(),
        "width shrink parity"
    );
    assert_eq!(
        cache.render_append(&doc, 120),
        render_with_palette(&doc, 120, &dark).as_slice(),
        "width grow parity"
    );
    let shorter = &doc[..split];
    assert_eq!(
        cache.render_append(shorter, 120),
        render_with_palette(shorter, 120, &dark).as_slice(),
        "shrink parity"
    );
}

#[test]
fn indented_top_level_fence_caches_and_later_ref_def_full_renders_parity() {
    let mut doc = String::from("Intro.\n\n  ```text\n");
    for index in 0..40 {
        doc.push_str(&format!(
            "type Row{index:04} = {{ [k: string]: T }}; const xs: T = xs[1]:;\n"
        ));
    }
    let body_end = doc.len();
    doc.push_str("```\n\nSee [docs].\n\n[docs]: /guide\n");
    let width = 72;
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    for chunk in doc.as_bytes().chunks(97) {
        acc.push_str(std::str::from_utf8(chunk).expect("ascii chunk"));
        let got = cache.render_append(&acc, width).to_vec();
        if acc.len() <= body_end {
            assert!(
                cache.open_fence_cached(),
                "indented fence body must stay in OpenFenceCache at {}",
                acc.len()
            );
            assert!(
                !cache.ref_def_marker_seen(),
                "fence body ]: must not latch the ref-def marker"
            );
        }
        assert_eq!(
            got,
            render(&acc, width),
            "indented fence parity at {}",
            acc.len()
        );
    }
    assert_eq!(acc, doc);
    let rendered: String = cache
        .lines()
        .iter()
        .map(|line| line.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains("(/guide)") && !rendered.contains("[docs]"),
        "definition after an indented fence must resolve:\n{rendered}"
    );
}

#[test]
fn split_bracket_colon_inside_fence_stays_incremental_and_outside_resolves() {
    let inside = "Intro.\n\n```ts\ntype M = { [k: string]: T };\n```\n\nDone.\n";
    let split = inside.find("]: ").expect("fixture ]:") + 1;
    let open_line_end = inside.find("```ts\n").expect("opener") + "```ts\n".len();
    let chunks = [
        &inside[..open_line_end],
        &inside[open_line_end..split],
        &inside[split..],
    ];
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    for chunk in chunks {
        acc.push_str(chunk);
        let got = cache.render_append(&acc, 72).to_vec();
        assert_eq!(
            got,
            render(&acc, 72),
            "inside-fence split parity at {}",
            acc.len()
        );
        assert!(
            !cache.ref_def_marker_seen(),
            "a split ] + : inside a fence must never latch reference checks"
        );
        if acc.len() < inside.len() && acc.contains("```ts\n") {
            assert!(
                cache.open_fence_cached(),
                "open fence cache must remain active"
            );
        }
    }
    assert_eq!(acc, inside);

    let outside = "See [docs].\n\n[docs]: /guide \"t\"\n";
    let split = outside.find("]: ").expect("fixture ]:") + 1;
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    for chunk in [&outside[..split], &outside[split..]] {
        acc.push_str(chunk);
        assert_eq!(
            cache.render_append(&acc, 60),
            render(&acc, 60).as_slice(),
            "outside split parity at {}",
            acc.len()
        );
    }
    assert_eq!(acc, outside);
    assert!(
        cache.ref_def_marker_seen(),
        "split ] + : outside a fence must latch reference checks"
    );
    let rendered: String = cache
        .lines()
        .iter()
        .map(|line| line.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains("(/guide)") && !rendered.contains("[docs]"),
        "split definition outside a fence must resolve:\n{rendered}"
    );
}

#[test]
fn large_fenced_definition_like_stream_stays_cached_then_closer_and_ref_def_same_chunk_resolves() {
    let mut doc = String::from("Intro.\n\n```ts\n");
    let fence_start = doc.find("```ts").expect("opener");
    for index in 0..1800 {
        doc.push_str(&format!(
            "type Row{index:04} = {{ [k: string]: T }}; const xs: T = xs[1]:;\n"
        ));
    }
    let close_at = doc.len();
    assert!(close_at - fence_start > 100 * 1024);
    doc.push_str("```\n\nSee [late].\n\n[late]: https://example.org/late \"Late\"\n");

    let width = 80;
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    let mut pos = 0;
    while pos < close_at {
        let end = (pos + 8192).min(close_at);
        acc.push_str(&doc[pos..end]);
        let got = cache.render_append(&acc, width).to_vec();
        assert!(
            cache.open_fence_cached(),
            "large fence body must stay on the open-fence cache at {end}"
        );
        assert!(
            !cache.ref_def_marker_seen(),
            "large fence body ]: must never latch authoritative ref-def parsing"
        );
        assert_eq!(
            cache.committed_bytes(),
            fence_start,
            "committed prefix must stay frozen before the fence"
        );
        assert_eq!(got, render(&acc, width), "large fence parity at {end}");
        pos = end;
    }
    acc.push_str(&doc[close_at..]);
    let got = cache.render_append(&acc, width).to_vec();
    assert_eq!(got, render(&acc, width), "closer + ref-def chunk parity");
    assert!(
        cache.ref_def_marker_seen(),
        "closer and reference definition in one chunk must latch checks"
    );
    let rendered: String = cache
        .lines()
        .iter()
        .map(|line| line.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains("https://example.org/late") && !rendered.contains("[late]"),
        "definition immediately after closing fence must resolve:\n{rendered}"
    );
}

#[test]
fn truncated_sliding_markdown_reuses_frozen_prefix_before_seam() {
    let mut head = String::new();
    for index in 0..3000 {
        head.push_str(&format!(
            "frozen paragraph {index} with several words for wrapping at 72 columns\n\n"
        ));
    }
    let seam = head.len();
    let mut tail = String::new();
    let mut cache = StreamingMarkdownCache::new();
    let mut first_committed = None;
    let mut last_doc = String::new();
    for step in 0..4 {
        for index in 0..400 {
            tail.push_str(&format!("sliding tail line {step}-{index} with words\n\n"));
        }
        let omitted = 1000usize + step * 111;
        last_doc = format!(
            "{head}\n… [truncated {omitted} bytes in TUI; full output saved in session] …\n{tail}"
        );
        let got = cache.render(&last_doc, 72).to_vec();
        assert_eq!(
            got,
            render(&last_doc, 72),
            "truncated sliding parity step {step}"
        );
        let committed = cache.committed_bytes();
        assert!(
            committed > 0,
            "frozen prefix blocks must commit before the seam"
        );
        assert!(
            committed <= seam,
            "commit boundary {committed} must stay before the truncation seam {seam}"
        );
        assert_eq!(
            *first_committed.get_or_insert(committed),
            committed,
            "frozen prefix boundary must stay stable across sliding tails"
        );
    }
    assert!(
        last_doc.len() > 256 * 1024,
        "sliding doc must exceed 256 KiB"
    );

    let resized = cache.render(&last_doc, 48).to_vec();
    assert_eq!(resized, render(&last_doc, 48), "width resize parity");
    let light = palette_for(Preset::Light);
    cache.set_palette(&light);
    assert_eq!(
        cache.render(&last_doc, 48),
        render_with_palette(&last_doc, 48, &light).as_slice(),
        "palette change parity"
    );
    let edited = last_doc.replacen("frozen paragraph 0 ", "edited paragraph 0 ", 1);
    assert_eq!(
        cache.render(&edited, 48),
        render(&edited, 48).as_slice(),
        "content edit parity"
    );
}

fn append_chunks_parity(chunks: &[&str], width: usize) -> StreamingMarkdownCache {
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    for chunk in chunks {
        acc.push_str(chunk);
        let got = cache.render_append(&acc, width).to_vec();
        assert_eq!(got, render(&acc, width), "chunk parity at {}", acc.len());
    }
    cache
}

#[test]
fn bare_cr_closing_fence_and_split_cr_reveal_reference_definitions() {
    let base = "See [r].\n\n```\ncode\n";
    let variants: [&[&str]; 5] = [
        &[base, "```\r[r]: /url\n"],
        &[base, "```\r", "\n"],
        &[base, "```\r", "[r]: /url\n"],
        &[base, "```", "\r", "[r]: /url\n"],
        &[base, "```\rAfter\n"],
    ];
    for (index, chunks) in variants.iter().enumerate() {
        let cache = append_chunks_parity(chunks, 60);
        let text: String = chunks.concat();
        let rendered: String = cache
            .lines()
            .iter()
            .map(|line| line.text())
            .collect::<Vec<_>>()
            .join("\n");
        if text.contains("[r]: /url") {
            assert!(
                rendered.contains("(/url)") && !rendered.contains("[r]"),
                "variant {index} must resolve the definition after bare CR:\n{rendered}"
            );
        }
    }
}

#[test]
fn indented_fence_tabs_match_full_render_for_indents_one_to_three() {
    let prefix = "  ```python\n  if ready:\n";
    let doc = format!("{prefix}\twork()\n    notify()\n```\n");
    let mut cache = StreamingMarkdownCache::new();
    assert_eq!(
        cache.render_append(prefix, 72).to_vec(),
        render(prefix, 72),
        "2-space fence prefix parity"
    );
    let got = cache.render_append(&doc, 72).to_vec();
    assert_eq!(got, render(&doc, 72), "2-space fence tab parity");
    let texts: Vec<String> = got.iter().map(|line| line.text()).collect();
    let work = texts
        .iter()
        .find(|line| line.contains("work()"))
        .expect("work line");
    let notify = texts
        .iter()
        .find(|line| line.contains("notify()"))
        .expect("notify line");
    let work_code = work.strip_prefix("│ ").unwrap_or(work);
    let notify_code = notify.strip_prefix("│ ").unwrap_or(notify);
    assert_eq!(
        work_code.chars().take_while(|c| *c == ' ').count(),
        notify_code.chars().take_while(|c| *c == ' ').count(),
        "tab indentation must align with spaces: {work:?} vs {notify:?}"
    );

    for indent in 1..=3usize {
        let spaces = " ".repeat(indent);
        let prefix = format!("{spaces}```text\n{spaces}first\n");
        for leading in ["\t", " \t", "  \t"] {
            let doc = format!("{prefix}{leading}code()\n```\n");
            let mut cache = StreamingMarkdownCache::new();
            assert_eq!(
                cache.render_append(&prefix, 72).to_vec(),
                render(&prefix, 72),
                "indent {indent} prefix parity"
            );
            let got = cache.render_append(&doc, 72).to_vec();
            assert_eq!(
                got,
                render(&doc, 72),
                "indent {indent} leading {leading:?} parity"
            );
            append_chunks_parity(&[&prefix, leading, "code()\n```\n"], 72);
        }
    }
}

#[test]
#[ignore = "timing probe; run with --ignored --nocapture"]
fn streaming_markdown_32k_timing_probe() {
    let doc = pure_fence_fixture();
    let chunks: Vec<&str> = doc
        .as_bytes()
        .chunks(1024)
        .map(|chunk| std::str::from_utf8(chunk).expect("ascii chunk"))
        .collect();
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    let started = Instant::now();
    let mut last = Vec::new();
    for chunk in &chunks {
        acc.push_str(chunk);
        last = cache.render_append(&acc, 72).to_vec();
    }
    let elapsed = started.elapsed();
    eprintln!(
        "perf_parity markdown timing: {} bytes, {} chunks in {:.2} ms",
        doc.len(),
        chunks.len(),
        elapsed.as_secs_f64() * 1000.0
    );
    assert_eq!(last, render(&doc, 72));
}

/// Best-of-three render time in milliseconds, so a noisy runner's stray pause does not decide.
fn best_ms(mut run: impl FnMut()) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..3 {
        let started = Instant::now();
        run();
        best = best.min(started.elapsed().as_secs_f64() * 1000.0);
    }
    best
}

type FullScalingCase = (&'static str, fn(usize) -> String);
type StreamScalingCase = (&'static str, Box<dyn Fn(usize) -> String>, usize);

/// One four-times-longer input must not cost sixteen times the work.
///
/// Each shape here (repeated adversarial inline markers, deep quotes/lists, wide sparse tables,
/// a single growing fence/list/table streamed through `render_append`) used to make a scanner
/// re-read the whole tail per line or per update. Linear is 4x, quadratic is 16x; the 9x ratio
/// gate tolerates noisy runners, and any render under 40 ms is fast enough whatever its ratio.
/// The whole test is kept well under 2 s in debug so it never slows `nextest`.
#[test]
fn adversarial_markdown_scaling_stays_linear_at_four_times_size() {
    let started = Instant::now();
    let full_cases: [FullScalingCase; 9] = [
        ("link openers", |n| "[a](".repeat(n)),
        ("open emphasis", |n| "**a ".repeat(n)),
        ("unclosed backticks", |n| "`a ``b ".repeat(n)),
        ("nested blockquotes", |n| format!("{} x", ">".repeat(n))),
        ("nested lists", |n| "- ".repeat(n / 10)),
        ("wide sparse table", |n| {
            format!(
                "{}|\n{}|\n{}|",
                "|a".repeat(n / 20),
                "|-".repeat(n / 20),
                "|b".repeat(n / 20)
            )
        }),
        ("open comments", |n| format!("x {}", "<!--".repeat(n))),
        ("address then parens", |n| {
            format!("https://a.b{}", ")".repeat(n))
        }),
        ("bare links", |n| "http://a.b/".repeat(n)),
    ];
    for (name, make) in full_cases {
        let small = make(2_000);
        let large = make(8_000);
        let before = best_ms(|| {
            std::hint::black_box(render(&small, 72));
        });
        let after = best_ms(|| {
            std::hint::black_box(render(&large, 72));
        });
        assert!(
            after < 40.0 || after / before.max(0.5) < 9.0,
            "{name}: 4x text is {after:.2} ms vs {before:.2} ms at 1x (ratio {:.1}, quadratic is 16)",
            after / before.max(0.5)
        );
    }

    let stream_cases: [StreamScalingCase; 3] = [
        (
            "growing code fence",
            Box::new(|rows| {
                let mut doc = String::from("Intro.\n\n```rust\n");
                for index in 0..rows {
                    doc.push_str(&format!("let x{index} = {index};\n"));
                }
                doc.push_str("```\n");
                doc
            }),
            40,
        ),
        (
            "growing list",
            Box::new(|rows| {
                (0..rows)
                    .map(|index| format!("- item {index} text\n"))
                    .collect()
            }),
            40,
        ),
        (
            "growing table",
            Box::new(|rows| {
                let mut doc = String::from("| a | b |\n| - | - |\n");
                for index in 0..rows {
                    doc.push_str(&format!("| {index} | value {index} |\n"));
                }
                doc
            }),
            10,
        ),
    ];
    for (name, make, base_rows) in stream_cases {
        let stream_ms = |rows: usize| -> f64 {
            let doc = make(rows);
            let chunks: Vec<String> = doc
                .as_bytes()
                .chunks(20)
                .map(|chunk| std::str::from_utf8(chunk).expect("ascii chunk").to_owned())
                .collect();
            best_ms(|| {
                let mut cache = StreamingMarkdownCache::new();
                let mut acc = String::new();
                for chunk in &chunks {
                    acc.push_str(chunk);
                    std::hint::black_box(cache.render_append(&acc, 72).len());
                }
            })
        };
        let before = stream_ms(base_rows);
        let after = stream_ms(base_rows * 4);
        assert!(
            after < 40.0 || after / before.max(0.5) < 9.0,
            "{name}: 4x stream is {after:.2} ms vs {before:.2} ms at 1x (ratio {:.1}, quadratic is 16)",
            after / before.max(0.5)
        );
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed.as_secs_f64() < 2.0,
        "adversarial scaling test must stay under 2 s in debug, took {elapsed:?}"
    );
}
