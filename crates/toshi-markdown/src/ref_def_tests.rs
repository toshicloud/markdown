//! Differential tests for [`StreamingMarkdownCache`] and the zero-regex CommonMark section 4.7
//! reference-definition candidate detector (`ref_def`).

use super::{StreamingMarkdownCache, ref_def, render, render_with_palette};
use crate::test_palettes::{Preset, palette_for};

#[test]
fn top_level_fence_proof_distinguishes_containers_and_html() {
    let top = "Intro.\n\n```text\ncode\n";
    assert!(ref_def::is_top_level_open_fence(
        top,
        top.find("```").unwrap()
    ));
    let indented = "Intro.\n\n  ```text\ncode\n";
    assert!(ref_def::is_top_level_open_fence(
        indented,
        indented.find("  ```").unwrap()
    ));
    let quoted = "> ```text\n> code\n";
    assert!(!ref_def::is_top_level_open_fence(
        quoted,
        quoted.find("```").unwrap()
    ));
    let listed = "- item\n\n  ```text\n  code\n";
    assert!(!ref_def::is_top_level_open_fence(
        listed,
        listed.find("```").unwrap()
    ));
    let html = "<!--\n```\n-->\n";
    assert!(!ref_def::is_top_level_open_fence(
        html,
        html.find("```").unwrap()
    ));
}

fn render_stream_chunks(
    doc: &str,
    width: usize,
    chunks: &[&str],
) -> (StreamingMarkdownCache, Vec<crate::types::Line>) {
    let mut cache = StreamingMarkdownCache::new();
    let mut out = Vec::new();
    let mut acc = String::new();
    for chunk in chunks {
        acc.push_str(chunk);
        out = cache.render_append(&acc, width).to_vec();
    }
    assert_eq!(acc, doc);
    (cache, out)
}

fn char_chunks(doc: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut idx = 0;
    for (next, _) in doc.char_indices().skip(1) {
        out.push(&doc[idx..next]);
        idx = next;
    }
    if idx < doc.len() {
        out.push(&doc[idx..]);
    }
    out
}

fn pseudo_random_chunks(doc: &str, seed: u64) -> Vec<&str> {
    let mut out = Vec::new();
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut idx = 0;
    while idx < doc.len() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let step = ((state >> 33) as usize % 17) + 1;
        let mut next = (idx + step).min(doc.len());
        while next < doc.len() && !doc.is_char_boundary(next) {
            next += 1;
        }
        out.push(&doc[idx..next]);
        idx = next;
    }
    out
}

fn assert_differential_parity(name: &str, doc: &str, width: usize) {
    let expected = render(doc, width);

    // 1. Single-chunk append.
    let (_, whole) = render_stream_chunks(doc, width, &[doc]);
    assert_eq!(
        whole, expected,
        "{name}: single-chunk render_append mismatch"
    );

    // 2. Char-by-char streaming.
    let chars = char_chunks(doc);
    let (_, by_char) = render_stream_chunks(doc, width, &chars);
    assert_eq!(
        by_char, expected,
        "{name}: char-by-char render_append mismatch"
    );

    // 3. Deterministic pseudo-random chunk splits across multiple seeds.
    for seed in [1_u64, 7, 42, 1337, 99991] {
        let chunks = pseudo_random_chunks(doc, seed);
        let (_, streamed) = render_stream_chunks(doc, width, &chunks);
        assert_eq!(
            streamed, expected,
            "{name}: random split seed={seed} mismatch"
        );
    }

    // 4. Full-buffer incremental `render()` path across random prefixes.
    let mut cache = StreamingMarkdownCache::new();
    let chunks = pseudo_random_chunks(doc, 2026);
    let mut acc = String::new();
    let mut last = Vec::new();
    for chunk in chunks {
        acc.push_str(chunk);
        last = cache.render(&acc, width).to_vec();
    }
    assert_eq!(last, expected, "{name}: render() prefix parity mismatch");
}

#[test]
fn non_reference_bracket_colons_stay_incremental_inside_and_outside_fences() {
    let cases = [
        (
            "ts_index_sig_fenced",
            "Intro paragraph explaining the index signature.\n\n```ts\ntype MapOf<T> = { [k: string]: T };\n```\n\nFollow-up text.",
        ),
        (
            "python_typing_fenced",
            "Python signature:\n\n```python\ndef parse(x: dict[str, Any]):\n    return x\n```\n\nDone.",
        ),
        (
            "rust_where_fenced",
            "Rust trait bound:\n\n```rust\nfn f<T>() where [T]: Trait {\n    let _ = 1;\n}\n```\n\nTrailing prose.",
        ),
        (
            "tilde_fence_log",
            "Log output:\n\n~~~text\n[INFO]: started server on 127.0.0.1:8080\n[WARN]: retrying connection\n~~~\n\nAfter log.",
        ),
        (
            "prose_code_syntax",
            "TypeScript uses [k: string]: T | undefined, Python uses dict[str, Any]: for types, Rust writes where [T]: Trait.\n\n[INFO]: started server cleanly.\n\nNext paragraph.",
        ),
    ];

    for (name, doc) in cases {
        assert!(
            !ref_def::has_reference_definitions(doc),
            "{name} should not contain CommonMark reference definitions"
        );
        assert_differential_parity(name, doc, 72);
        let chunks = char_chunks(doc);
        let (cache, _) = render_stream_chunks(doc, 72, &chunks);
        assert!(
            cache.committed_bytes() > 0,
            "{name}: streaming cache must stay incremental instead of latching document_links"
        );
    }
}

#[test]
fn transient_candidate_line_recovers_to_incremental_mode_once_invalidated() {
    // `[INFO]: ok` is transiently a valid ref-def before ` — passed\n` arrives.
    let doc = "Header paragraph.\n\n[INFO]: ok — passed all checks.\n\nFinal paragraph after log.\n\nTail.";
    assert_differential_parity("transient_candidate", doc, 68);
    let chunks = [
        "Header paragraph.\n\n",
        "[INFO]: ok",
        " — passed all checks.\n\n",
        "Final paragraph after log.\n\n",
        "Tail.",
    ];
    let (cache, out) = render_stream_chunks(doc, 68, &chunks);
    assert_eq!(out, render(doc, 68));
    assert!(
        cache.committed_bytes() > 0,
        "transient candidate that turned invalid must not permanently disable incremental commits"
    );
}

#[test]
fn split_fence_delimiters_and_blockquote_fences_match_full_render() {
    let cases = [
        (
            "split_backtick_fence_with_ref_syntax",
            "See [foo].\n\n```md\n[foo]: /inside-fence\n```\n\nEnd.",
        ),
        (
            "partial_closing_fence_not_a_close",
            "See [foo].\n\n```md\n```not_a_close\n[foo]: /still-inside\n```\n\nEnd.",
        ),
        (
            "blockquote_fence_exited_without_close_then_real_ref",
            "See [a].\n\n> ```\n> [fake]: /nope\n\n[a]: /real \"yes\"\n",
        ),
        (
            "pending_dest_followed_by_fence_opener",
            "See [foo].\n\n[foo]:\n```\nnot a dest\n```\n",
        ),
    ];

    for (name, doc) in cases {
        assert_differential_parity(name, doc, 64);
    }
}

#[test]
fn commonmark_section_4_7_examples_192_to_218_match_full_render() {
    let cases = [
        // Ex. 192: basic ref def with double-quoted title
        ("ex192_basic", "[foo]: /url \"title\"\n\n[foo]"),
        // Ex. 193: indented label + multi-line title
        (
            "ex193_indented_multiline_title",
            "   [foo]: \n      /url  \n           'the title'  \n\n[foo]",
        ),
        // Ex. 194: special chars & parenthesized title
        (
            "ex194_paren_title",
            "[Foo*bar\\]]:my_(url) 'title (with parens)'\n\n[Foo*bar\\]]",
        ),
        // Ex. 195: angle-bracket destination + multi-line title
        (
            "ex195_angle_dest_multiline_title",
            "[Foo bar]:\n<my url>\n'title'\n\n[Foo bar]",
        ),
        // Ex. 196: title spanning multiple lines
        (
            "ex196_multiline_title",
            "[foo]: /url '\ntitle\nline1\nline2\n'\n\n[foo]",
        ),
        // Ex. 198: destination on next line (uncommitted-tail probe)
        ("ex198_next_line_dest", "[foo]:\n/url\n\n[foo]"),
        // Ex. 201: empty angle-bracket destination
        ("ex201_empty_angle_dest", "[foo]: <>\n\n[foo]"),
        // Ex. 204: escaped backslash right before closing bracket
        ("ex204_escaped_backslash", "[foo\\\\]: /url\n\n[foo\\\\]"),
        // Ex. 205: escaped opening bracket is NOT a reference definition
        ("ex205_escaped_open", "\\[foo]: /url\n\n[foo]"),
        // Ex. 208: multi-line link label (no `[` on the line containing `]:`)
        (
            "ex208_multiline_label",
            "Paragraph referencing [foo bar].\n\n[foo\nbar]: /url \"multi-line label\"\n",
        ),
        // Ex. 209: case-insensitive collapsed reference
        (
            "ex209_case_insensitive",
            "See [FOO] later.\n\nParagraph two.\n\n[foo]: /url",
        ),
        // Ex. 214: invalid trailing text on title line falls back cleanly
        (
            "ex214_extra_trailing_text",
            "[foo]: /url \"title\" ok\n\n[foo]",
        ),
        // Ex. 215: title on next line invalid -> ref def still valid without title
        (
            "ex215_bad_next_line_title",
            "[foo]: /url\n\"title\" ok\n\n[foo]",
        ),
        // Ex. 216: 4-space indented code block is NOT a ref def
        (
            "ex216_four_space_code",
            "    [foo]: /url \"title\"\n\n[foo]",
        ),
        // Ex. 218: container-prefixed ref defs (blockquote & list item)
        ("ex218_blockquote_ref", "> [a]: /u \"bq\"\n\nSee [a]."),
        ("ex218_list_ref", "- [a]: /u \"li\"\n\nSee [a]."),
        (
            "ex218_blockquote_multiline_label",
            "See [foo bar].\n\n> [foo\n> bar]: /u\n",
        ),
        ("ex218_list_multiline_dest", "See [a].\n\n- [a]:\n  /u\n"),
        (
            "ex218_ordered_list_indented_ref",
            "100. item\n\n     [a]: /u\n\nSee [a].",
        ),
        // Late EOF reference definitions with and without trailing newline
        (
            "late_eof_no_newline",
            "First paragraph with [late].\n\n```rust\nlet x = 1;\n```\n\nSecond paragraph.\n\n[late]: https://example.com/late",
        ),
        (
            "late_eof_multiline_dest_no_newline",
            "First paragraph with [late].\n\nSecond paragraph.\n\n[late]:\nhttps://example.com/late",
        ),
        // Blank line cancels pending destination
        ("blank_line_cancels_pending", "[foo]:\n\n/url\n\n[foo]"),
    ];

    for (name, doc) in cases {
        assert_differential_parity(name, doc, 60);
    }
}

#[test]
fn uncommitted_tail_multiline_dest_triggers_as_soon_as_url_completes() {
    let mut cache = StreamingMarkdownCache::new();
    let mut acc = String::from("Read [docs] carefully.\n\n");
    let _ = cache.render_append(&acc, 60);
    // `[docs]:\n` is pending a destination on the next chunk — must not commit past it.
    acc.push_str("[docs]:\n");
    let _ = cache.render_append(&acc, 60);
    acc.push_str("https://example.com/docs");
    let final_lines = cache.render_append(&acc, 60).to_vec();
    assert_eq!(final_lines, render(&acc, 60));
}

#[test]
fn list_indented_unclosed_fences_still_resolve_reference_definitions_after_dedent() {
    let cases = [
        (
            "list_indented_fence_dedent",
            "See [docs].\n\n- item\n\n  ```text\n  sample\n\n[docs]: /guide\n",
        ),
        (
            "list_marker_inline_fence_dedent",
            "See [docs].\n\n- ```text\n  sample\n\n[docs]: /guide\n",
        ),
        (
            "ordered_list_indented_fence_dedent",
            "See [docs].\n\n1. item\n   ```text\n   sample\n\n[docs]: /guide\n",
        ),
        (
            "blockquote_list_indented_fence_dedent",
            "See [docs].\n\n> - item\n>\n>   ```text\n>   sample\n>\n> [docs]: /guide\n",
        ),
        (
            "list_with_nested_blockquote_then_indented_fence_dedent",
            "See [docs].\n\n- item\n\n  > quote\n\n  ```text\n  sample\n\n[docs]: /guide\n",
        ),
    ];

    for (name, doc) in cases {
        assert!(
            ref_def::has_candidate(doc),
            "{name}: ref_def scanner must detect candidate after container dedent"
        );
        assert!(
            ref_def::has_reference_definitions(doc),
            "{name}: pulldown-cmark must recognize the reference definition"
        );
        let full = render(doc, 72);
        let rendered_text: String = full.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n");
        assert!(
            rendered_text.contains("(/guide)"),
            "{name}: rendered output must actually resolve [docs] to /guide, got:\n{rendered_text}"
        );
        assert!(
            !rendered_text.contains("[docs]"),
            "{name}: unresolved [docs] literal leaked into output:\n{rendered_text}"
        );
        assert_differential_parity(name, doc, 72);
    }
}

#[test]
fn top_level_indented_fences_closing_at_column_zero_resolve_following_reference_definitions() {
    let cases = [
        (
            "top_level_two_space_fence_closed_at_col0",
            "See [docs].\n\n  ```text\n```\n\n[docs]: /guide\n",
        ),
        (
            "top_level_three_space_fence_closed_at_col0",
            "See [docs].\n\n   ```text\n```\n\n[docs]: /guide\n",
        ),
        (
            "top_level_two_space_fence_with_body_closed_at_col0",
            "See [docs].\n\n  ```text\nline 1\n  line 2\n```\n\n[docs]: /guide\n",
        ),
        (
            "blockquote_two_space_fence_closed_at_col0",
            "See [docs].\n\n>   ```text\n> ```\n>\n> [docs]: /guide\n",
        ),
    ];

    for (name, doc) in cases {
        assert!(
            ref_def::has_candidate(doc),
            "{name}: ref_def scanner must detect candidate after top-level indented fence closes"
        );
        assert!(
            ref_def::has_reference_definitions(doc),
            "{name}: pulldown-cmark must recognize the reference definition"
        );
        let full = render(doc, 72);
        let rendered_text: String = full.iter().map(|l| l.text()).collect::<Vec<_>>().join("\n");
        assert!(
            rendered_text.contains("(/guide)"),
            "{name}: rendered output must resolve [docs] to /guide, got:\n{rendered_text}"
        );
        assert!(
            !rendered_text.contains("[docs]"),
            "{name}: unresolved [docs] literal leaked into output:\n{rendered_text}"
        );
        assert_differential_parity(name, doc, 72);
    }

    // Normal code blocks without `]:` stay on the incremental fast path with zero ref-def probes.
    let clean_code = "Intro.\n\n```rust\nfn main() { println!(\"hi\"); }\n```\n\nDone.\n";
    assert!(
        !ref_def::has_candidate(clean_code),
        "code block without `]:` must skip pulldown-cmark reference-definition checks"
    );
    assert_differential_parity("clean_code_fast_path", clean_code, 72);
    let (clean_cache, _) = render_stream_chunks(clean_code, 72, &char_chunks(clean_code));
    assert!(clean_cache.committed_bytes() > 0);

    // Code block containing `[docs]: /guide` inside column-0 fence renders identically to full render
    // and stays incremental (never latching document_links).
    let col0_fenced = "Intro.\n\n```\n[docs]: /guide\n```\n\nDone.\n";
    assert!(!ref_def::has_reference_definitions(col0_fenced));
    assert_differential_parity("col0_fenced_ref_syntax", col0_fenced, 72);
    let (cache, _) = render_stream_chunks(col0_fenced, 72, &char_chunks(col0_fenced));
    assert!(cache.committed_bytes() > 0);
}

#[test]
fn two_append_tilde_fence_and_html_comment_repros_resolve_and_match_full_render() {
    // 1. Two-append repro with list-indented tilde fence + col-0 tilde + late ref def.
    let c1 = "See [docs].\n\n- item\n\n  ~~~text\n~~~\n";
    let c2 = "sample\n~~~\n\n[docs]: /guide\n";
    let full_tilde = format!("{c1}{c2}");
    let (_, streamed_tilde) = render_stream_chunks(&full_tilde, 72, &[c1, c2]);
    let expected_tilde = render(&full_tilde, 72);
    assert_eq!(streamed_tilde, expected_tilde);
    let text_tilde: String = streamed_tilde
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text_tilde.contains("(/guide)") && !text_tilde.contains("[docs]"),
        "tilde fence repro must resolve [docs] to /guide:\n{text_tilde}"
    );
    assert_differential_parity("two_append_tilde_with_ref", &full_tilde, 72);

    // 2. Two-append repro with HTML comment containing a backtick fence + late ref def.
    let h1 = "See [docs].\n\n<!--\n```\n-->\n\n";
    let h2 = "[docs]: /guide\n";
    let full_html = format!("{h1}{h2}");
    let (_, streamed_html) = render_stream_chunks(&full_html, 72, &[h1, h2]);
    let expected_html = render(&full_html, 72);
    assert_eq!(streamed_html, expected_html);
    let text_html: String = streamed_html
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text_html.contains("(/guide)") && !text_html.contains("[docs]"),
        "HTML comment fence repro must resolve [docs] to /guide:\n{text_html}"
    );
    assert_differential_parity("two_append_html_comment_with_ref", &full_html, 72);

    // 3. Same HTML comment with multi-line destination split across chunks.
    let hm1 = "See [docs].\n\n<!--\n```\n-->\n\n[docs]:\n";
    let hm2 = "/guide\n";
    let full_html_ml = format!("{hm1}{hm2}");
    let (_, streamed_html_ml) = render_stream_chunks(&full_html_ml, 72, &[hm1, hm2]);
    assert_eq!(streamed_html_ml, render(&full_html_ml, 72));
    assert_differential_parity("two_append_html_comment_multiline_dest", &full_html_ml, 72);

    // 4. Two-append tilde repro WITHOUT ref def: streaming must match full render identically.
    let n1 = "Intro.\n\n- item\n\n  ~~~text\n~~~\n";
    let n2 = "sample\n~~~\n\nAfter.\n";
    let full_no_ref = format!("{n1}{n2}");
    let (_, streamed_no_ref) = render_stream_chunks(&full_no_ref, 72, &[n1, n2]);
    assert_eq!(streamed_no_ref, render(&full_no_ref, 72));
    assert_differential_parity("two_append_tilde_no_ref", &full_no_ref, 72);

    // 5. HTML comment containing backtick fence + unfinished angle-bracket destination split across chunks.
    let ha1 = "See [docs].\n\n<!--\n```\n-->\n\n[docs]: </guide";
    let ha2 = ">\n";
    let full_html_angle = format!("{ha1}{ha2}");
    let (_, streamed_html_angle) = render_stream_chunks(&full_html_angle, 72, &[ha1, ha2]);
    let expected_html_angle = render(&full_html_angle, 72);
    assert_eq!(streamed_html_angle, expected_html_angle);
    let text_html_angle: String = streamed_html_angle
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text_html_angle.contains("(/guide)") && !text_html_angle.contains("[docs]"),
        "split angle-bracket destination after HTML comment fence must resolve /guide:\n{text_html_angle}"
    );
    assert_differential_parity(
        "two_append_html_comment_split_angle_dest",
        &full_html_angle,
        72,
    );

    // 6. HTML comment containing backtick fence + split multi-line title across chunks.
    let ht1 = "See [docs].\n\n<!--\n```\n-->\n\n[docs]: /guide \"tit";
    let ht2 = "le\"\n";
    let full_html_title = format!("{ht1}{ht2}");
    let (_, streamed_html_title) = render_stream_chunks(&full_html_title, 72, &[ht1, ht2]);
    let expected_html_title = render(&full_html_title, 72);
    assert_eq!(streamed_html_title, expected_html_title);
    let text_html_title: String = streamed_html_title
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text_html_title.contains("(/guide)") && !text_html_title.contains("[docs]"),
        "split title after HTML comment fence must resolve /guide:\n{text_html_title}"
    );
    assert_differential_parity("two_append_html_comment_split_title", &full_html_title, 72);
}

/// Fragments that meet at every kind of block boundary, half of them with a definition or a
/// reference.
const FRAGMENTS: &[&str] = &[
    "Plain words that wrap over the width of the pane when there are enough of them.\n\n",
    "See [docs] and [Docs][ref], or [none].\n",
    "\n",
    "# Heading with [ref]\n",
    "Setext [docs]\n---\n",
    "- item [ref]\n- second\n\n  more of it\n",
    "1. one\n2. two [docs]\n",
    "> quoted [ref]\n> goes on\n\n",
    "> [!NOTE]\n> See [ref]\n>\n> more\n",
    "> [!WARNING] Title [docs]\n",
    "1. one\n\n   [ref]: /in-item\n",
    "10. ten [docs]\n\n    [docs]: /deep\n\n",
    "-\n",
    "| a | [docs] |\n| --- | --- |\n| 1 | [ref] |\n\n",
    "```rust\nlet x = [ref];\n```\n",
    "~~~\n[docs]: /in-code\n",
    "~~~\n",
    "***\n",
    "    indented [ref]\n\n",
    "<div>\n[docs]\n</div>\n\n",
    "[ref]: https://example.org/a_(b)?x=1&amp;y=<2>\n",
    "[docs]: </guide path> 'title'\n",
    "[DOCS]: /second\n\n",
    "[stra\u{df}e]: /road\n\n",
    "Along [STRASSE] and [two\nwords].\n\n",
    "[two words]: /two \"a\ntitle\"\n\n",
    "> [quoted]: /q\n\nSee [quoted].\n\n",
    "Bold **[ref]** and ![img][docs] \\[ref] `[ref]`.\n\n",
];

#[test]
fn documents_with_definitions_match_full_render_at_every_prefix() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 33) as usize % bound
    };
    let light = palette_for(Preset::Light);
    let mut compared = 0;
    for round in 0..150 {
        let doc: String = (0..next(9) + 3)
            .map(|_| FRAGMENTS[next(FRAGMENTS.len())])
            .collect();
        let step = next(12) + 1;
        let mut append = StreamingMarkdownCache::new();
        append.set_palette(&light);
        let mut edited = StreamingMarkdownCache::new();
        let mut end = 0;
        while end < doc.len() {
            end = doc.ceil_char_boundary(end + step);
            let prefix = &doc[..end];
            let got = append.render_append(prefix, 34).to_vec();
            let got_edited = edited.render(prefix, 34).to_vec();
            // Without a definition the line renderer draws, which other tests cover.
            if ref_def::has_reference_definitions(prefix) {
                compared += 1;
                let want = render_with_palette(prefix, 34, &light);
                assert!(
                    got == want,
                    "round {round}, append to {end} by {step} of {doc:?}\ngot:\n{}\nwant:\n{}",
                    text_of(&got),
                    text_of(&want)
                );
                let want = render(prefix, 34);
                assert!(
                    got_edited == want,
                    "round {round}, render to {end} by {step} of {doc:?}\ngot:\n{}\nwant:\n{}",
                    text_of(&got_edited),
                    text_of(&want)
                );
            }
        }
    }
    assert!(
        compared > 1000,
        "only {compared} prefixes held a definition"
    );
}

/// How the parser reads a block depends on the definition right above it, and it stretches a list over
/// the definitions below. Each case here once drew differently from a render of the whole document.
#[test]
fn a_block_right_under_a_definition_reads_as_it_does_in_the_document() {
    for doc in [
        "[ref]: /u\n    indented [ref]\n\nEnd.\n",
        "See [ref].\n\n[ref]: /u\n- item [ref]\n- second\n\nEnd.\n",
        "See [ref].\n\n[ref]: /u\n-\n-\n\nEnd.\n",
        "- item\n\n[ref]: /u\n    indented [ref]\n\nEnd.\n",
        "Text.\n\n-\n[ref]: /u\n    indented [ref]\n\nEnd.\n",
        "[ref]: /u\n\n-\n\n    indented [ref]\n\nEnd.\n",
        "[ref]: /a\n[ref]: /b\n    indented [ref]\n\nEnd.\n",
    ] {
        let mut cache = StreamingMarkdownCache::new();
        for end in 1..=doc.len() {
            let prefix = &doc[..end];
            assert_eq!(
                cache.render_append(prefix, 40),
                render(prefix, 40),
                "at {prefix:?}"
            );
        }
    }
}

fn text_of(lines: &[crate::types::Line]) -> String {
    lines
        .iter()
        .map(|line| line.text())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_late_definition_redraws_only_the_blocks_that_use_it() {
    let mut doc = String::from("First, see [ref] for more.\n\n");
    for n in 0..20 {
        doc.push_str(&format!(
            "Paragraph {n} without a link.\n\n```rust\nlet n = {n};\n```\n\n"
        ));
    }
    doc.push_str("Then [other] and [ref] again.\n\n");
    let mut cache = StreamingMarkdownCache::new();
    cache.render_append(&doc, 60);
    assert!(cache.links.is_none());

    // The first definition: of 42 committed blocks, the two with a `[` are drawn again.
    doc.push_str("[ref]: https://example.org/a\n");
    assert_eq!(cache.render_append(&doc, 60), render(&doc, 60));
    let draws =
        |cache: &StreamingMarkdownCache| cache.links.as_ref().expect("links").committed_draws;
    assert_eq!(draws(&cache), 2, "blocks without `[` must keep their lines");
    assert!(cache.committed_bytes() > 0);
    assert!(text_of(cache.lines()).contains("see ref (https://example.org/a) for more"));

    // Another one: only the block that names it.
    doc.push_str("[other]: /o\n");
    assert_eq!(cache.render_append(&doc, 60), render(&doc, 60));
    assert_eq!(
        draws(&cache),
        3,
        "a definition redraws only the blocks that name it"
    );

    // Prose after them is committed once each, and redraws nothing above.
    doc.push_str("\nMore prose.\n\nAnd more.\n\n");
    assert_eq!(cache.render_append(&doc, 60), render(&doc, 60));
    assert_eq!(draws(&cache), 5);
}

#[test]
fn an_open_fence_stays_cached_after_a_definition() {
    let mut doc = String::from("See [ref].\n\n[ref]: /a\n\n```rust\n");
    let mut cache = StreamingMarkdownCache::new();
    for n in 0..50 {
        doc.push_str(&format!("let x{n} = [ref];\n"));
        assert_eq!(cache.render_append(&doc, 60), render(&doc, 60));
        assert!(cache.open_fence_cached(), "line {n}");
    }
    doc.push_str("```\nDone, see [ref].\n");
    assert_eq!(cache.render_append(&doc, 60), render(&doc, 60));
    assert!(!cache.open_fence_cached());
}
