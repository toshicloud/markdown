use super::*;
use crate::test_palettes::{Preset, palette_for};
use crate::{render, render_with_palette};

fn find_span<'a>(lines: &'a [Line], needle: &str) -> Option<&'a Span> {
    lines
        .iter()
        .flat_map(|l| l.0.iter())
        .find(|s| s.text.contains(needle))
}

#[test]
fn stateful_rust_nested_block_comments_and_raw_strings() {
    let md = concat!(
        "```rust\n",
        "/* outer\n",
        "   /* nested */\n",
        "   still comment\n",
        "*/ let after = 1;\n",
        "let s = r#\"line one \"quoted\"\n",
        "line two\n",
        "\"#; fn end() {}\n",
        "```\n",
    );
    let lines = render(md, 80);
    assert_eq!(
        find_span(&lines, "still comment").unwrap().style,
        Style::fg(Color::Grey).italic()
    );
    assert_eq!(
        find_span(&lines, "let").unwrap().style,
        Style::fg(Color::Magenta)
    );
    assert_eq!(
        find_span(&lines, "line two").unwrap().style,
        Style::fg(Color::Green)
    );
    assert_eq!(
        find_span(&lines, "fn").unwrap().style,
        Style::fg(Color::Magenta)
    );

    // Verify direct HighlightState transitions including nested depth.
    let mut state = HighlightState::Normal;
    let _ = highlight_code_line_stateful(Lang::Rust, "/* outer /* inner */", &mut state);
    assert_eq!(state, HighlightState::BlockComment(1));
    let _ = highlight_code_line_stateful(Lang::Rust, "still */", &mut state);
    assert_eq!(state, HighlightState::Normal);
    let _ = highlight_code_line_stateful(Lang::Rust, "let x = r##\"open \"#", &mut state);
    assert_eq!(state, HighlightState::RawString(2));
    let _ = highlight_code_line_stateful(Lang::Rust, "close\"##;", &mut state);
    assert_eq!(state, HighlightState::Normal);
}

#[test]
fn stateful_python_triple_quotes_template_literals_and_html_comments() {
    let py_md = "```python\ndoc = \"\"\"first line\nsecond line\n\"\"\"\ndef f(): pass\n```";
    let py_lines = render(py_md, 80);
    assert_eq!(
        find_span(&py_lines, "second line").unwrap().style,
        Style::fg(Color::Green)
    );
    assert_eq!(
        find_span(&py_lines, "def").unwrap().style,
        Style::fg(Color::Magenta)
    );

    let mut state = HighlightState::Normal;
    let _ = highlight_code_line_stateful(Lang::Python, "s = '''open", &mut state);
    assert_eq!(state, HighlightState::TripleQuote(b'\''));
    let sp = highlight_code_line_stateful(Lang::Python, "inside def'''", &mut state);
    assert_eq!(sp[0].style, Style::fg(Color::Green));
    assert_eq!(state, HighlightState::Normal);

    let mut ts_state = HighlightState::Normal;
    let _ = highlight_code_line_stateful(Lang::JsTs, "const s = `hello", &mut ts_state);
    assert_eq!(ts_state, HighlightState::TemplateLiteral);
    let ts_sp = highlight_code_line_stateful(Lang::JsTs, "world const` + 1", &mut ts_state);
    assert_eq!(ts_sp[0].style, Style::fg(Color::Green));
    assert_eq!(ts_state, HighlightState::Normal);

    let mut html_state = HighlightState::Normal;
    let _ = highlight_code_line_stateful(Lang::Html, "<!-- start", &mut html_state);
    assert_eq!(html_state, HighlightState::HtmlComment);
    let html_sp = highlight_code_line_stateful(Lang::Html, "middle --><div>", &mut html_state);
    assert_eq!(html_sp[0].style, Style::fg(Color::Grey).italic());
    assert_eq!(html_state, HighlightState::Normal);
}

#[test]
fn diff_highlighting_expanded_languages_and_longest_line_fallback() {
    let diff_md = concat!(
        "```diff\n",
        "diff --git a/x.rs b/x.rs\n",
        "--- a/x.rs\n",
        "+++ b/x.rs\n",
        "@@ -1,2 +1,2 @@\n",
        "-let old = 1;\n",
        "+let new = 2;\n",
        " context\n",
        "```\n",
    );
    let lines = render(diff_md, 80);
    assert_eq!(
        find_span(&lines, "diff --git").unwrap().style,
        Style::fg(Color::Grey).dim()
    );
    assert_eq!(
        find_span(&lines, "--- a/x.rs").unwrap().style,
        Style::fg(Color::Grey).dim()
    );
    assert_eq!(
        find_span(&lines, "+++ b/x.rs").unwrap().style,
        Style::fg(Color::Grey).dim()
    );
    assert_eq!(
        find_span(&lines, "@@ -1,2").unwrap().style,
        Style::fg(Color::Cyan).dim()
    );
    assert_eq!(
        find_span(&lines, "-let old").unwrap().style,
        Style::fg(Color::Red)
    );
    assert_eq!(
        find_span(&lines, "+let new").unwrap().style,
        Style::fg(Color::Green)
    );
    assert_eq!(
        find_span(&lines, " context").unwrap().style,
        Style::default()
    );

    for (raw, expected) in [
        ("diff", Lang::Diff),
        ("patch", Lang::Diff),
        ("c", Lang::C),
        ("cpp", Lang::Cpp),
        ("java", Lang::Java),
        ("cs", Lang::CSharp),
        ("kotlin", Lang::Kotlin),
        ("swift", Lang::Swift),
        ("rb", Lang::Ruby),
        ("php", Lang::Php),
        ("html", Lang::Html),
        ("xml", Lang::Xml),
        ("css", Lang::Css),
        ("dockerfile", Lang::Dockerfile),
        ("ini", Lang::Ini),
        ("env", Lang::Ini),
        ("console", Lang::Console),
    ] {
        assert_eq!(detect_lang(raw), expected, "detect_lang({raw})");
    }
    assert_eq!(lang_name_for_path("deploy/Dockerfile"), "dockerfile");
    assert_eq!(lang_name_for_path("src/app.cpp"), "cpp");
    assert_eq!(lang_name_for_path("ui/style.css"), "css");

    // Console prompt styling.
    let cons = highlight_code_line("$ export FOO=1", "console");
    assert_eq!(cons[0].text.as_ref(), "$ ");
    assert_eq!(cons[0].style, Style::fg(Color::Cyan).dim());
    assert_eq!(cons[1].text.as_ref(), "export");
    assert_eq!(cons[1].style, Style::fg(Color::Magenta));
    let out_line = highlight_code_line("plain output", "console");
    assert_eq!(out_line[0].style, Style::default());

    // LONGEST_LINE fallback renders plain and preserves state.
    let mut state = HighlightState::BlockComment(1);
    let long = "x".repeat(LONGEST_LINE + 1);
    let fallback = highlight_code_line_stateful(Lang::Rust, &long, &mut state);
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].style, Style::default());
    assert_eq!(state, HighlightState::BlockComment(1));
}

#[test]
fn tab_stops_align_to_four_column_grid() {
    let lines = vec![Cow::Borrowed("a\tb\tcd\te")];
    let mut out = Vec::new();
    render_code_block(&lines, "text", true, 0, 40, &mut out);
    assert_eq!(out[1].text(), "│ a   b   cd  e");

    let wrapped = wrap_code_spans(&[Span::borrowed("a\tb", Style::default())], 0, 40);
    assert_eq!(wrapped[0].text(), "│ a   b");
}

#[test]
fn narrow_table_renders_records_and_boxed_table_omits_unwrapped_body_rules() {
    let narrow_md = "| Command | Description | Flag |\n|---|---|---|\n| build | compiles project | --release |\n| test | | --all |\n";
    // Three columns with long words require more than 24 columns to stay readable.
    let narrow = render(narrow_md, 24);
    let texts: Vec<String> = narrow.iter().map(Line::text).collect();
    assert!(
        !texts.iter().any(|l| l.starts_with('┌')),
        "expected records fallback: {texts:?}"
    );
    assert!(
        texts.iter().any(|l| l.starts_with("Command: build")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(String::is_empty),
        "expected blank line between records: {texts:?}"
    );
    assert!(
        texts.iter().any(|l| l.contains("Description: –")),
        "{texts:?}"
    );
    assert!(find_span(&narrow, "Command").unwrap().style.bold);
    for l in &narrow {
        assert!(l.width() <= 24, "line exceeded width 24: {:?}", l.text());
    }

    // Boxed single-line rows omit body dividers (only header separator `├`).
    let compact_md = "| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n";
    let compact = render(compact_md, 40);
    let compact_rules = compact.iter().filter(|l| l.text().starts_with('├')).count();
    assert_eq!(
        compact_rules,
        1,
        "expected only header rule: {:?}",
        compact.iter().map(Line::text).collect::<Vec<_>>()
    );

    // Boxed table with wrapped body cell emits dividers between body rows.
    let wrap_md = "| Key | Notes |\n|---|---|\n| alpha | a long enough explanation to wrap inside the cell |\n| beta | short |\n";
    let wrapped = render(wrap_md, 34);
    let wrap_rules = wrapped.iter().filter(|l| l.text().starts_with('├')).count();
    assert_eq!(
        wrap_rules,
        2,
        "expected header + body divider: {:?}",
        wrapped.iter().map(Line::text).collect::<Vec<_>>()
    );
}

#[test]
fn fence_titles_display_for_attributes_and_bare_paths() {
    for (md, expected) in [
        (
            "```rust title=\"src/lib.rs\"\nfn a() {}\n```",
            "┌─ rust · src/lib.rs",
        ),
        (
            "```ts filename=\"app.ts\"\nconst x = 1;\n```",
            "┌─ ts · app.ts",
        ),
        ("```py file='run.py'\npass\n```", "┌─ py · run.py"),
        (
            "```rs src/main.rs\nfn main() {}\n```",
            "┌─ rs · src/main.rs",
        ),
        ("```rust {1-3}\nfn b() {}\n```", "┌─ rust"),
    ] {
        let lines = render(md, 60);
        assert_eq!(lines[0].text(), expected, "md={md:?}");
    }
}

#[test]
fn gfm_callouts_render_all_five_alerts_and_degrade_unknown() {
    let cases = [
        ("NOTE", "Note", Color::Cyan),
        ("TIP", "Tip", Color::Green),
        ("IMPORTANT", "Important", Color::Magenta),
        ("WARNING", "Warning", Color::Yellow),
        ("CAUTION", "Caution", Color::Red),
    ];
    for (tag, label, color) in cases {
        let md = format!("> [!{tag}] Custom\n> Body line here.\n");
        let lines = render(&md, 60);
        assert_eq!(lines[0].text(), format!("▌ {label} · Custom"), "tag={tag}");
        assert_eq!(lines[0].0[0].style, Style::fg(color));
        assert_eq!(lines[0].0[1].style, Style::fg(color).bold());
        assert_eq!(lines[1].text(), "▌ Body line here.", "tag={tag}");
        assert_eq!(lines[1].0[0].style, Style::fg(color));
    }

    let unknown = render("> [!UNKNOWN]\n> Still a quote.\n", 60);
    assert!(
        unknown[0].text().starts_with("▎ "),
        "{:?}",
        unknown.iter().map(Line::text).collect::<Vec<_>>()
    );
    assert!(!unknown[0].text().starts_with('▌'));
}

#[test]
fn tree_fences_style_guides_bold_dirs_and_align_comments() {
    let md = concat!(
        "```tree\n",
        "src/ # source root\n",
        "├── main.rs # entry\n",
        "└── util/ # helpers\n",
        "    └── fmt.rs # formatting\n",
        "```\n",
    );
    let wide = render(md, 60);
    assert_eq!(wide[0].text(), "┌─ tree");
    assert!(find_span(&wide, "src/").unwrap().style.bold);
    assert!(find_span(&wide, "util/").unwrap().style.bold);
    assert!(!find_span(&wide, "main.rs").unwrap().style.bold);
    assert_eq!(
        find_span(&wide, "├── ").unwrap().style,
        Style::fg(Color::Grey).dim()
    );
    assert_eq!(
        find_span(&wide, "# entry").unwrap().style,
        Style::fg(Color::Grey).dim()
    );

    // All comments align into one display column when width allows.
    let comment_cols: Vec<usize> = wide
        .iter()
        .filter_map(|l| {
            let t = l.text();
            t.find('#').map(|pos| crate::types::str_width(&t[..pos]))
        })
        .collect();
    assert_eq!(comment_cols.len(), 4);
    assert!(
        comment_cols.windows(2).all(|w| w[0] == w[1]),
        "misaligned comments: {comment_cols:?}"
    );

    // Narrow terminal degrades cleanly without panicking or dropping content.
    let narrow = render(md, 20);
    let narrow_flat: String = narrow
        .iter()
        .map(|l| l.text().strip_prefix("│ ").unwrap_or(&l.text()).to_owned())
        .collect();
    assert!(
        narrow_flat.contains("# formatting"),
        "narrow={narrow_flat:?}"
    );
    for l in &narrow {
        assert!(l.width() <= 20, "tree line wider than 20: {:?}", l.text());
    }
}

#[test]
fn inline_code_stays_together_and_underline_does_not_bleed_onto_spaces() {
    let md = "Run `git status` now";
    let lines = render(md, 12);
    assert_eq!(lines[0].text(), "Run");
    assert_eq!(lines[1].text(), "git status");
    assert_eq!(lines[2].text(), "now");

    // Long inline-code span still wraps naturally when it exceeds line width.
    let long_md = "Run `git status --short --branch`";
    let long_lines = render(long_md, 14);
    assert!(long_lines.iter().all(|l| l.width() <= 14));

    // Underline on a link does not bleed onto the separating space before following prose.
    let link_md = "[Docs](https://example.com) next";
    let palette = palette_for(Preset::Dark);
    let link_lines = render_with_palette(link_md, 80, &palette);
    let link_line = &link_lines[0];
    let space_after_docs = link_line
        .0
        .iter()
        .find(|s| s.text.as_ref() == " ")
        .expect("separating space");
    assert!(
        !space_after_docs.style.underline,
        "underline bled onto space: {space_after_docs:?}"
    );

    // Space inside the link stays underlined.
    let multi_link = render_with_palette("[two words](https://example.com) end", 80, &palette);
    let inner_link = find_span(&multi_link, "two words").expect("multi-word link");
    assert!(inner_link.style.underline);
}

#[test]
fn streaming_callout_parity_and_callout_with_reference_definition() {
    use crate::StreamingMarkdownCache;

    let doc = "> [!NOTE]\n> Body line\n\nAfter.\n";
    let mut cache = StreamingMarkdownCache::new();
    for chunk in [
        "> [!NOTE]\n",
        "> [!NOTE]\n> Body line\n",
        "> [!NOTE]\n> Body line\n\n",
        doc,
    ] {
        let got = cache.render_append(chunk, 60);
        assert_eq!(got, render(chunk, 60), "chunk={chunk:?}");
    }
    let final_lines = cache.lines();
    assert_eq!(final_lines[0].text(), "▌ Note");
    assert_eq!(final_lines[0].0[0].style, Style::fg(Color::Cyan));
    assert_eq!(final_lines[1].text(), "▌ Body line");
    assert_eq!(final_lines[1].0[0].style, Style::fg(Color::Cyan));

    // Also byte-by-byte streaming parity for a titled callout followed by prose.
    let titled = "> [!TIP] Fast path\n> Line one\n> Line two\n\nDone.\n";
    let mut byte_cache = StreamingMarkdownCache::new();
    for end in 1..=titled.len() {
        let prefix = &titled[..end];
        if titled.is_char_boundary(end) {
            assert_eq!(
                byte_cache.render_append(prefix, 60),
                render(prefix, 60),
                "prefix={prefix:?}"
            );
        }
    }

    // Callout inside a document containing a reference link definition still renders as a callout
    // AND resolves the document-scoped reference link inside its body.
    let ref_doc = concat!(
        "See [docs][ref].\n\n",
        "> [!WARNING] Heads up\n",
        "> Check [docs][ref] here.\n\n",
        "> [!UNKNOWN]\n",
        "> Plain quote.\n\n",
        "[ref]: https://example.com\n",
    );
    let rendered = render(ref_doc, 80);
    let texts: Vec<String> = rendered.iter().map(Line::text).collect();
    let hdr = rendered
        .iter()
        .find(|l| l.text() == "▌ Warning · Heads up")
        .unwrap_or_else(|| panic!("missing callout header in {texts:?}"));
    assert_eq!(hdr.0[0].style, Style::fg(Color::Yellow));
    let body = rendered
        .iter()
        .find(|l| l.text().contains("Check docs (https://example.com) here."))
        .unwrap_or_else(|| panic!("missing resolved callout body in {texts:?}"));
    assert_eq!(body.0[0].text.as_ref(), "▌ ");
    assert_eq!(body.0[0].style, Style::fg(Color::Yellow));
    assert!(
        rendered
            .iter()
            .any(|l| l.text().starts_with("▎ ") && l.text().contains("[!UNKNOWN]")),
        "unknown alert should stay plain blockquote: {texts:?}"
    );
    let mut ref_cache = StreamingMarkdownCache::new();
    assert_eq!(ref_cache.render_append(ref_doc, 80), rendered);
}

#[test]
fn long_inline_code_span_wraps_in_linear_time() {
    use std::time::Instant;

    let make_md = |words: usize| -> String {
        let mut s = String::from("Prefix `");
        for i in 0..words {
            if i > 0 {
                s.push(' ');
            }
            s.push_str("tok");
        }
        s.push('`');
        s
    };

    // Wide width exercises the span-start cache (early-stop at `cont_avail` alone would still be
    // O(N^2) when `cont_avail` is as large as the span).
    let small = make_md(2_000);
    let large = make_md(8_000);
    // Warm up allocator.
    let _ = render(&small, 40);

    let t0 = Instant::now();
    let small_lines = render(&small, 40);
    let d_small = t0.elapsed();
    assert!(small_lines.iter().all(|l| l.width() <= 40));

    let t1 = Instant::now();
    let large_lines = render(&large, 40);
    let d_large = t1.elapsed();
    assert!(large_lines.iter().all(|l| l.width() <= 40));

    let t2 = Instant::now();
    let wide_lines = render(&large, 32_000);
    let d_wide = t2.elapsed();
    assert_eq!(wide_lines.len(), 2);
    assert_eq!(wide_lines[0].text(), "Prefix");

    // 4x input should scale ~linearly (allow generous headroom for noisy CI runners while
    // failing hard on O(N^2) blowups).
    assert!(
        d_large.as_millis() < 500 && d_wide.as_millis() < 500,
        "non-linear inline wrap: small={d_small:?} large={d_large:?} wide={d_wide:?}"
    );
    let baseline_us = d_small.as_micros().max(2_000);
    assert!(
        d_wide.as_micros() <= baseline_us * 16,
        "quadratic inline wrap at wide width: small={d_small:?} wide={d_wide:?}"
    );
}

#[test]
fn deeply_nested_blockquotes_scale_linearly() {
    use std::time::Instant;

    let make_nested = |depth: usize| format!("{}x\n", "> ".repeat(depth));
    let small = make_nested(500);
    let large = make_nested(2_000);

    // Warm up allocator.
    let _ = render(&small, 72);

    let t0 = Instant::now();
    let small_lines = render(&small, 72);
    let d_small = t0.elapsed();
    assert!(!small_lines.is_empty());

    let t1 = Instant::now();
    let large_lines = render(&large, 72);
    let d_large = t1.elapsed();
    assert!(!large_lines.is_empty());

    let base_us = d_small.as_micros().max(1_000);
    let ratio = d_large.as_micros() as f64 / base_us as f64;
    assert!(
        d_large.as_millis() < 40 || ratio < 9.0,
        "nested blockquotes scaled quadratically: 1x={d_small:?} 4x={d_large:?} ratio={ratio:.1}"
    );

    // Verify a nested callout inside a plain blockquote still renders cleanly.
    let nested_callout = "> > [!NOTE]\n> > Inside plain quote\n\n[ref]: https://example.com\n";
    let nc_lines = render(nested_callout, 60);
    assert_eq!(nc_lines[0].text(), "▎ ▌ Note");
    assert_eq!(nc_lines[1].text(), "▎ ▌ Inside plain quote");
}
