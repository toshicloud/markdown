use super::*;

fn find_span<'a>(lines: &'a [Line], needle: &str) -> Option<&'a Span> {
    lines
        .iter()
        .flat_map(|l| l.0.iter())
        .find(|s| s.text.contains(needle))
}

#[test]
fn headings_strip_markers_and_apply_hierarchy_and_inline() {
    let md = "# Title\n## Section\n### Sub **bold**\n";
    let lines = render(md, 60);
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0].text(), "Title");
    assert_eq!(lines[0].0[0].style, Style::fg(Color::Cyan).bold());
    assert_eq!(lines[1].text(), "");

    assert_eq!(lines[2].text(), "Section");
    assert_eq!(lines[2].0[0].style, Style::fg(Color::Blue).bold());
    assert_eq!(lines[3].text(), "");

    assert_eq!(lines[4].text(), "Sub bold");
    assert!(lines[4].0.iter().all(|s| s.style.bold));
}

#[test]
fn inline_bold_italic_strikethrough_code_and_escapes() {
    let md = "**bold** __also__ *it* _em_ ***both*** ~~gone~~ `x *y* _z_` \\*lit\\*";
    let lines = render(md, 120);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text(), "bold also it em both gone x *y* _z_ *lit*");
    assert!(find_span(&lines, "bold").unwrap().style.bold);
    assert!(find_span(&lines, "also").unwrap().style.bold);
    assert!(find_span(&lines, "it").unwrap().style.italic);
    assert!(find_span(&lines, "em").unwrap().style.italic);
    let both = find_span(&lines, "both").unwrap();
    assert!(both.style.bold && both.style.italic);
    let gone = find_span(&lines, "gone").unwrap();
    assert!(gone.style.strikethrough);
    assert_eq!(gone.style.fg, Color::Grey);
    let code = find_span(&lines, "x *y* _z_").unwrap();
    assert_eq!(code.style.fg, Color::Cyan);
    assert!(!code.style.italic);
}

#[test]
fn snake_case_identifiers_are_not_italicized() {
    let md = "Use foo_bar_baz and my__var__name with _real italic_ here.";
    let lines = render(md, 100);
    assert_eq!(
        lines[0].text(),
        "Use foo_bar_baz and my__var__name with real italic here."
    );
    let snake = find_span(&lines, "foo_bar_baz").unwrap();
    assert!(!snake.style.italic);
    let dunder = find_span(&lines, "my__var__name").unwrap();
    assert!(!dunder.style.bold);
    let em = find_span(&lines, "real italic").unwrap();
    assert!(em.style.italic);
}

#[test]
fn links_underline_label_and_show_dim_url_safely() {
    let md =
        "[Docs](https://example.com) [https://same.io](https://same.io) [bad](javascript:alert(1))";
    let lines = render(md, 120);
    let text = lines[0].text();
    assert!(text.contains("Docs (https://example.com)"));
    assert!(text.contains("https://same.io"));
    assert!(!text.contains("(https://same.io)"));
    assert!(text.contains("bad"));
    assert!(!text.contains("javascript:"));
    let docs = find_span(&lines, "Docs").unwrap();
    assert!(docs.style.underline);
    let url = find_span(&lines, "(https://example.com)").unwrap();
    assert_eq!(url.style.fg, Color::Grey);
    assert!(!url.style.dim);
}

#[test]
fn inline_code_distinguishes_references_from_commands_and_expressions() {
    let references = "https://github.com/example/project.rs/pull/1900
        http://localhost:4342/docs file:///opt/example/project/Cargo.toml#L10
        ssh://host/repo ws://host wss://host?a=b agent/kernel/policy/src/gate/last.rs
        agent/kernel/policy/src/gate/last.rs:428-443 src/lib.rs ./src/main.rs ../Cargo.toml
        ~/notes/project /var/log/example/foo.log agent/bins/ /etc/hosts src/pack/read
        ./target ../foo ~/repo /foo.rs /foo:12 src/foo:12-34 pack/edit.rs:10-20";
    for text in references.split_whitespace() {
        assert!(inline::is_path_or_url(text), "{text}");
    }

    let code = "hard_asks protected_paths TIMEOUT set_clock_override {:.1}s #1897 eval --flag
        /restart /mode /help / code_search/read/edit/patch Dark/Light a/b read/edit foo/bar
        **/*.pem foo/{a,b}.rs std::io::Result a/b:not-a-line https:// ftp://host/path
        foo//bar.rs a/b?c.rs x/y(z).rs src/[ab].rs foo::bar/baz.rs x/y->z.rs";
    for text in code
        .split_whitespace()
        .chain(["", "a -> b", "a b/c.rs", "https://a\x07"])
    {
        assert!(!inline::is_path_or_url(text), "{text:?}");
    }
}

#[test]
fn streamed_links_and_inline_references_are_underlined_without_pills() {
    use crate::test_palettes::{Preset, palette_for};

    let md = "`src/lib.rs` `https://example.org`\n\n[Docs](https://docs) [`last.rs`](file:///src/last.rs)\n\n`hard_asks` `/mode` `--help` `a/b` `#1897`";
    let mut cache = StreamingMarkdownCache::new();
    for preset in [
        Preset::Dark,
        Preset::Light,
        Preset::HighContrast,
        Preset::Ansi16,
    ] {
        let palette = palette_for(preset);
        cache.set_palette(&palette);
        for end in 1..=md.len() {
            let prefix = &md[..end];
            let expected = render_with_palette(prefix, 60, &palette);
            assert_eq!(
                cache.render_append(prefix, 60),
                expected,
                "{preset:?} {prefix:?}"
            );
        }
        let style = |text| find_span(cache.lines(), text).unwrap().style;
        let reference = Style::fg(palette.link_fg).underline();
        for text in ["src/lib.rs", "https://example.org", "Docs", "last.rs"] {
            assert_eq!(style(text), reference, "{preset:?} {text}");
        }
        let pill = Style::fg(palette.inline_code_fg).bg(palette.inline_code_bg);
        for text in ["hard_asks", "/mode", "--help", "a/b", "#1897"] {
            assert_eq!(style(text), pill, "{preset:?} {text}");
        }
    }
}

#[test]
fn streaming_unclosed_inline_and_fence_degrade_gracefully() {
    let partial = "Hello **unclosed *it `code ~~strike [link](https://ex";
    let lines = render(partial, 120);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text(), partial);

    let partial_code = "```rust\nfn main() {\n    println!(\"hi\");";
    let code_lines = render(partial_code, 60);
    assert_eq!(code_lines[0].text(), "┌─ rust");
    assert!(code_lines[1].text().starts_with("│ fn main()"));
    assert!(code_lines[2].text().starts_with("│     println!"));
    // No closing footer while fence is unclosed.
    assert!(!code_lines.last().unwrap().text().starts_with("└───"));
}

#[test]
fn fenced_code_block_highlights_languages_and_closes() {
    let md = "```rust\n// comment\nfn add(x: usize) -> usize {\n    println!(\"ok\");\n    x + 42\n}\n```";
    let lines = render(md, 60);
    assert_eq!(lines[0].text(), "┌─ rust");
    assert_eq!(lines.last().unwrap().text(), "└───");
    assert_eq!(
        find_span(&lines, "// comment").unwrap().style,
        Style::fg(Color::Grey).italic()
    );
    assert_eq!(find_span(&lines, "fn").unwrap().style.fg, Color::Magenta);
    assert_eq!(find_span(&lines, "usize").unwrap().style.fg, Color::Cyan);
    assert_eq!(find_span(&lines, "println!").unwrap().style.fg, Color::Cyan);
    assert_eq!(find_span(&lines, "\"ok\"").unwrap().style.fg, Color::Green);
    assert_eq!(find_span(&lines, "42").unwrap().style.fg, Color::Yellow);

    // Also test JSON, Python, SQL, and empty lang with ~~~ fence.
    let json_md = "```json\n{\"key\": \"val\", \"n\": 7}\n```";
    let jl = render(json_md, 60);
    assert_eq!(find_span(&jl, "\"key\"").unwrap().style.fg, Color::Cyan);
    assert_eq!(find_span(&jl, "\"val\"").unwrap().style.fg, Color::Green);
    assert_eq!(find_span(&jl, "7").unwrap().style.fg, Color::Yellow);

    let tilde_md = "~~~\nplain line\n~~~";
    let tl = render(tilde_md, 40);
    assert_eq!(tl[0].text(), "┌───");
    assert_eq!(tl[1].text(), "│ plain line");
    assert_eq!(tl[2].text(), "└───");
}

#[test]
fn gfm_table_renders_box_borders_alignment_and_wrapping() {
    let md = "\
| Name | Align | Score |
|:-----|:-----:|------:|
| **Alice** | `ok` | 100 |
| Bob with a longer description | hi | 7 |
";
    let lines = render(md, 44);
    assert!(lines[0].text().starts_with('┌'));
    assert!(lines[0].text().ends_with('┐'));
    assert!(lines.last().unwrap().text().starts_with('└'));
    assert!(lines.last().unwrap().text().ends_with('┘'));
    // Every line fits within requested width.
    for l in &lines {
        assert!(
            l.width() <= 44,
            "table line wider than 44: {} ({})",
            l.text(),
            l.width()
        );
    }
    // Inline styles inside cells are preserved.
    assert!(find_span(&lines, "Alice").unwrap().style.bold);
    assert_eq!(find_span(&lines, "ok").unwrap().style.fg, Color::Cyan);
}

#[test]
fn narrow_table_falls_back_without_panicking() {
    let md = "| A | B | C |\n|---|---|---|\n| 1 | 2 | 3 |\n";
    let lines = render(md, 8);
    assert!(!lines.is_empty());
    for l in &lines {
        assert!(l.width() <= 8);
    }
}

#[test]
fn lists_tasks_blockquotes_and_rules() {
    let md = "\
- top item that wraps nicely across lines
  - nested item
    - deep item
- [x] done task
- [ ] open task
1. first ordered
2. second ordered

> quoted **text**
>> nested quote

---
";
    let lines = render(md, 30);
    let all: Vec<String> = lines.iter().map(Line::text).collect();
    assert!(all.iter().any(|l| l.starts_with("• top item")));
    assert!(all.iter().any(|l| l.starts_with("  ◦ nested item")));
    assert!(all.iter().any(|l| l.starts_with("    ▪ deep item")));
    assert!(all.iter().any(|l| l.starts_with("✓ done task")));
    assert!(all.iter().any(|l| l.starts_with("☐ open task")));
    assert!(all.iter().any(|l| l.starts_with("1. first ordered")));
    assert!(all.iter().any(|l| l.starts_with("▎ quoted text")));
    assert!(all.iter().any(|l| l.starts_with("▎ ▎ nested quote")));
    assert!(all.iter().any(|l| l == &"─".repeat(30)));
    assert_eq!(find_span(&lines, "✓ ").unwrap().style.fg, Color::Green);
    assert_eq!(find_span(&lines, "☐ ").unwrap().style.fg, Color::Grey);
}

#[test]
fn multibyte_cjk_emoji_and_narrow_width_never_panic() {
    let md = "# こんにちは 🚀\n\n日本語の**太字テスト**と`コード🔥`と表：\n\n| 列A | 列B |\n|---|---|\n| 漢字 | 🎉🎊 |\n\n```rust\nlet s = \"こんにちは🦀\";\n```\n";
    for w in [0, 1, 2, 5, 10, 20, 80] {
        let lines = render(md, w);
        assert!(!lines.is_empty(), "empty render for width {w}");
    }
}

#[test]
fn code_highlighting_covers_all_supported_languages_and_rust_lifetimes() {
    // Rust lifetime `'a` must not swallow the rest of the line as a string.
    let rust_md = "```rs\nfn pick<'a>(s: &'a str) -> char { 'x' }\n```";
    let rl = render(rust_md, 80);
    assert_eq!(find_span(&rl, "'a").unwrap().style.fg, Color::Cyan);
    assert_eq!(find_span(&rl, "'x'").unwrap().style.fg, Color::Green);
    assert_eq!(find_span(&rl, "str").unwrap().style.fg, Color::Cyan);

    // TypeScript, Python, Shell, TOML, YAML, Go, SQL.
    let cases = [
        ("ts", "const x: MyType = `hi`; // note", "const", "`hi`"),
        ("py", "def run(n): return 'ok' # cmt", "def", "'ok'"),
        ("sh", "export FOO=\"bar\" # shell", "export", "\"bar\""),
        ("toml", "name = \"app\" # key", "name", "\"app\""),
        ("yaml", "enabled: true # flag", "enabled", "true"),
        ("go", "func main() { return `raw` }", "func", "`raw`"),
        (
            "sql",
            "select * from users where id = 1 -- q",
            "select",
            "1",
        ),
    ];
    for (lang, code, tok1, tok2) in cases {
        let md = format!("```{lang}\n{code}\n```");
        let lines = render(&md, 80);
        assert!(
            find_span(&lines, tok1).is_some(),
            "missing {tok1} for {lang}"
        );
        assert!(
            find_span(&lines, tok2).is_some(),
            "missing {tok2} for {lang}"
        );
    }
}

#[test]
fn paragraphs_soft_wrap_and_preserve_blank_lines_between_blocks() {
    let md = "First paragraph\ncontinues here.\n\n\nSecond paragraph.";
    let lines = render(md, 40);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].text(), "First paragraph continues here.");
    assert_eq!(lines[1].text(), "");
    assert_eq!(lines[2].text(), "Second paragraph.");
}

#[test]
fn table_respects_left_center_right_alignment() {
    let md = "| L | C | R |\n|:---|:---:|---:|\n| a | b | c |\n| 12345 | 12345 | 12345 |\n";
    let lines = render(md, 40);
    // Row with single chars `a`, `b`, `c` is at index 3 (top, header, sep, row0).
    let row0 = lines[3].text();
    assert_eq!(row0, "│ a     │   b   │     c │");
}

#[test]
fn parse_link_handles_backslash_before_multibyte_utf8_without_panic() {
    for input in [
        "[a\\é](https://example.com)",
        "[label](https://ex/\\日)",
        "[a\\é",
        "[label](https://ex/\\é",
    ] {
        let lines = render(input, 80);
        assert!(
            !lines.is_empty(),
            "should render {input:?} without panicking"
        );
    }
}

#[test]
fn deeply_nested_and_repeated_unclosed_delimiters_stay_linear_and_safe() {
    let nested = format!("{}hi{}", "**".repeat(100), "**".repeat(100));
    let lines = render(&nested, 80);
    assert!(lines.iter().any(|l| l.text().contains("hi")));

    let unclosed_brackets = "[a ".repeat(4_000);
    let unclosed_bold = "**a ".repeat(4_000);
    let b_lines = render(&unclosed_brackets, 80);
    let s_lines = render(&unclosed_bold, 80);
    assert!(!b_lines.is_empty() && !s_lines.is_empty());

    // Trailing two spaces after a literal backslash should NOT strip the backslash.
    let slash_spaces = render("path\\  \nnext", 40);
    assert_eq!(slash_spaces[0].text(), "path\\");
    assert_eq!(slash_spaces[1].text(), "next");
}

#[test]
fn streaming_cache_chunk_by_chunk_matches_full_render_exactly() {
    let doc = "\
# Main Heading

First paragraph with **bold**, *italic*, ~~strike~~, `inline  code`, and [Docs](https://example.com).
Continues on a second line.

- top item with wrapping prose that spans lines
  - nested item
- [x] done task
- [ ] open task
1. ordered one
2. ordered two

> quoted **text**
>> nested quote

---

| Name | Align | Score |
|:-----|:-----:|------:|
| **Alice** | `ok` | 100 |
| Bob | hi | 7 |

```rust
// comment with 日本語
fn add(a: usize, b: usize) -> usize {
    let msg = \"hello\";

    a + b + 42
}
```

~~~python
def greet(name):
    return f'hi {name}'
~~~

#

Final paragraph after empty heading and code blocks 🚀.
";
    let chars: Vec<char> = doc.chars().collect();
    for width in [30, 60] {
        for chunk_size in [1, 3, 7, 15] {
            let mut cache = StreamingMarkdownCache::new();
            let mut acc = String::with_capacity(doc.len());
            for chunk in chars.chunks(chunk_size) {
                acc.extend(chunk);
                let got = cache.render(&acc, width).to_vec();
                let expected = render(&acc, width);
                assert_eq!(
                    got,
                    expected,
                    "mismatch at width={width} chunk_size={chunk_size} len={}",
                    acc.len()
                );
            }
        }
    }
}

#[test]
fn streaming_cache_advances_committed_bytes_and_reuses_open_fence() {
    let mut cache = StreamingMarkdownCache::new();
    let mut text = String::new();

    // Stream 100 paragraphs (~300 lines) and verify committed_bytes advances monotonically.
    for i in 0..100 {
        text.push_str(&format!(
            "Paragraph {i} with **bold** and `code_{i}` content.\n\n"
        ));
        let lines = cache.render(&text, 60);
        assert_eq!(lines, render(&text, 60).as_slice());
    }
    let committed_after_paras = cache.committed_bytes();
    assert!(
        committed_after_paras > text.len() - 16,
        "expected prefix to be committed, got {committed_after_paras} / {}",
        text.len()
    );

    // Stream an open 60-line Rust fenced code block line-by-line (including a blank line inside).
    text.push_str("```rust\n");
    assert_eq!(cache.render(&text, 60), render(&text, 60).as_slice());
    assert!(
        cache.open_fence.is_some(),
        "open fence fast path should be active"
    );

    for i in 0..60 {
        if i == 30 {
            text.push('\n');
        } else {
            text.push_str(&format!("let v_{i}: usize = {i};\n"));
        }
        let lines = cache.render(&text, 60);
        assert_eq!(lines, render(&text, 60).as_slice());
        assert!(
            cache.open_fence.is_some(),
            "open fence must stay active at line {i}"
        );
    }

    // Partial closing fence without newline yet.
    text.push_str("```");
    assert_eq!(cache.render(&text, 60), render(&text, 60).as_slice());

    // Complete closing fence + trailing paragraph.
    text.push_str("\n\nDone.\n");
    assert_eq!(cache.render(&text, 60), render(&text, 60).as_slice());
    assert!(cache.open_fence.is_none());
    assert!(cache.committed_bytes() > committed_after_paras);

    // Re-rendering identical text hits the fast no-op path.
    let cached_again = cache.render(&text, 60).to_vec();
    assert_eq!(cached_again, render(&text, 60));

    // Changing width invalidates and produces exact parity at the new width.
    let narrowed = cache.render(&text, 32).to_vec();
    assert_eq!(narrowed, render(&text, 32));

    // Mutating the prefix invalidates safely and produces exact parity.
    let mutated = text.replacen("Paragraph 0", "Edited 0000", 1);
    assert_eq!(cache.render(&mutated, 32), render(&mutated, 32).as_slice());
}

#[test]
fn streaming_cache_commits_single_line_blocks_without_blank_lines() {
    let mut cache = StreamingMarkdownCache::new();
    let mut text = String::new();

    // Stream uninterrupted headings, HRs, list items, ordered items, task items, and blockquotes
    // with zero blank lines; committed_bytes must advance on every `\n`-terminated block.
    let blocks = [
        "# Heading One\n",
        "## Heading Two\n",
        "---\n",
        "- first bullet with **bold**\n",
        "  - nested bullet\n",
        "- [x] completed task\n",
        "- [ ] open task\n",
        "1. ordered one\n",
        "2. ordered two\n",
        "> quoted line one\n",
        ">> nested quote\n",
    ];
    for block in blocks {
        text.push_str(block);
        let lines = cache.render_append(&text, 60);
        assert_eq!(lines, render(&text, 60).as_slice());
        assert_eq!(
            cache.committed_bytes(),
            text.len(),
            "expected single-line block {block:?} to commit immediately without blank lines"
        );
    }

    // Edge cases where `|` could turn a single-line block or paragraph line into a pipe table,
    // plus closed fences and tables followed immediately by other blocks with no blank lines.
    let tricky = "\
- item | col
| --- | --- |
| a | b |
# After table
> quote | col
| --- | --- |
| c | d |
Intro paragraph
Header | Col
| --- | --- |
| e | f |
```rust
let x = 1;
```
- list right after fence
> quote right after list
";
    let chars: Vec<char> = tricky.chars().collect();
    let mut tricky_cache = StreamingMarkdownCache::new();
    let mut acc = String::with_capacity(tricky.len());
    for ch in chars {
        acc.push(ch);
        assert_eq!(
            tricky_cache.render_append(&acc, 60),
            render(&acc, 60).as_slice(),
            "mismatch at len={} acc={acc:?}",
            acc.len()
        );
    }
    assert_eq!(tricky_cache.committed_bytes(), tricky.len());
}

#[test]
fn streaming_cache_render_append_fast_path_skips_prefix_rehash_and_matches_render() {
    let mut cache = StreamingMarkdownCache::new();
    let mut text = String::new();

    for i in 0..40 {
        text.push_str(&format!("- list item {i} with `code_{i}`\n"));
        assert_eq!(cache.render_append(&text, 60), render(&text, 60).as_slice());
    }
    text.push_str("```rust\n");
    assert_eq!(cache.render_append(&text, 60), render(&text, 60).as_slice());
    for i in 0..30 {
        text.push_str(&format!("let x_{i} = {i};\n"));
        assert_eq!(cache.render_append(&text, 60), render(&text, 60).as_slice());
        assert!(cache.open_fence.is_some());
    }
    text.push_str("```\n");
    assert_eq!(cache.render_append(&text, 60), render(&text, 60).as_slice());
    assert_eq!(cache.committed_bytes(), text.len());

    // Proves `render_append` skips O(L) prefix re-hashing: modifying a byte inside the already
    // committed prefix while appending leaves the cached prefix lines intact, whereas `render`
    // detects the hash change and re-renders.
    let mut mutated = text.replacen("list item 0", "CHANGED 000", 1);
    mutated.push_str("- trailing\n");
    let append_lines = cache.render_append(&mutated, 60).to_vec();
    assert!(
        append_lines[0].text().contains("list item 0"),
        "render_append fast path should not re-hash committed prefix"
    );
    let validated_lines = cache.render(&mutated, 60).to_vec();
    assert_eq!(validated_lines, render(&mutated, 60));
    assert!(validated_lines[0].text().contains("CHANGED 000"));

    // Width change and length shrink still safely rebuild in `render_append`.
    assert_eq!(
        cache.render_append(&mutated, 36),
        render(&mutated, 36).as_slice()
    );
    let shorter = "- short\n";
    assert_eq!(
        cache.render_append(shorter, 36),
        render(shorter, 36).as_slice()
    );
}

#[test]
fn standalone_html_blocks_are_flushed_and_not_dropped() {
    let single = render("<div>hello</div>", 60);
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].text(), "<div>hello</div>");

    let multi = render("<details>\n  <summary>Info</summary>\n</details>\n", 60);
    let texts: Vec<String> = multi.iter().map(Line::text).collect();
    assert_eq!(
        texts,
        vec!["<details>", "<summary>Info</summary>", "</details>"]
    );

    let inline = render("before <span>mid</span> after", 60);
    assert_eq!(inline.len(), 1);
    assert_eq!(inline[0].text(), "before <span>mid</span> after");
}

#[test]
fn indented_fences_crlf_blockquotes_lists_and_streaming_parity() {
    // 1. Indented fence (2 spaces) dedents body lines and preserves streaming parity with CRLF.
    let indented_fence = "  ```rust\r\n  let x = 1;\r\n    let y = 2;\r\n  ```\r\n";
    let fenced_lines = render(indented_fence, 60);
    assert_eq!(fenced_lines[0].text(), "┌─ rust");
    assert_eq!(fenced_lines[1].text(), "│ let x = 1;");
    assert_eq!(fenced_lines[2].text(), "│   let y = 2;");
    assert_eq!(fenced_lines[3].text(), "└───");

    let mut fence_cache = StreamingMarkdownCache::new();
    let mut acc = String::new();
    for ch in indented_fence.chars() {
        acc.push(ch);
        assert_eq!(
            fence_cache.render(&acc, 60),
            render(&acc, 60).as_slice(),
            "indented CRLF fence parity mismatch at len={} acc={acc:?}",
            acc.len()
        );
    }

    // 2. Blockquote code fence + empty `>` separator lines.
    let quoted_fence = "> intro\n>\n> ```rust\n> let a = 1;\n> ```\n>>\n> outro\n";
    let q_lines: Vec<String> = render(quoted_fence, 60).iter().map(Line::text).collect();
    assert_eq!(
        q_lines,
        vec![
            "▎ intro",
            "▎ ",
            "▎ ┌─ rust",
            "▎ │ let a = 1;",
            "▎ └───",
            "▎ ▎ ",
            "▎ outro",
        ]
    );

    // 3. 4-space nested-list continuations are not boxed as indented code blocks.
    let nested_list = "\
- top item
  - nested item
    continuation **bold** line
    second continuation line
Next paragraph";
    let list_lines: Vec<String> = render(nested_list, 60).iter().map(Line::text).collect();
    assert!(
        !list_lines.iter().any(|l| l.starts_with("┌───")),
        "4-space list continuation must not be boxed as code: {list_lines:?}"
    );
    assert_eq!(
        list_lines,
        vec![
            "• top item",
            "  ◦ nested item",
            "    continuation bold line second continuation line",
            "Next paragraph",
        ]
    );

    // 4. `- # Heading` and `1. ## Subheading` keep their list markers.
    let list_headings = "- # Heading\n1. ## Subheading\n";
    let lh = render(list_headings, 60);
    assert_eq!(
        lh.len(),
        2,
        "must not emit a separate lone bullet line: {lh:?}"
    );
    assert_eq!(lh[0].text(), "• Heading");
    assert_eq!(
        find_span(&lh, "Heading").unwrap().style,
        Style::fg(Color::Cyan).bold()
    );
    assert_eq!(lh[1].text(), "1. Subheading");
    assert_eq!(
        find_span(&lh, "Subheading").unwrap().style,
        Style::fg(Color::Blue).bold()
    );

    // 5. Combined chunk-by-chunk streaming parity across all new cases.
    let combined = format!(
        "{indented_fence}\n{quoted_fence}\n{nested_list}\n\n{list_headings}\n<div>end</div>\n"
    );
    for chunk_size in [1, 5] {
        let mut cache = StreamingMarkdownCache::new();
        let mut append_cache = StreamingMarkdownCache::new();
        let chars: Vec<char> = combined.chars().collect();
        let mut buf = String::new();
        for chunk in chars.chunks(chunk_size) {
            buf.extend(chunk);
            let expected = render(&buf, 60);
            assert_eq!(
                cache.render(&buf, 60),
                expected.as_slice(),
                "cache.render parity mismatch at chunk_size={chunk_size} len={}",
                buf.len()
            );
            assert_eq!(
                append_cache.render_append(&buf, 60),
                expected.as_slice(),
                "cache.render_append parity mismatch at chunk_size={chunk_size} len={}",
                buf.len()
            );
        }
    }
}

#[test]
fn inline_code_pill_background_respects_all_presets_and_streaming_parity() {
    use crate::test_palettes::{Preset, palette_for};
    use crate::types::contrast_ratio;

    let md = "# Heading\n\n### H3 with `hcode`\n\n- bullet with `inline  code` and a   b\n\n1. ordered item\n\n```rust\nlet x = 1;\n```\n";

    // 1. Dark & HighContrast: #a6adc8 fg + Default bg (no pill); soft-grey list markers; headings #54aafa bold.
    for preset in [Preset::Dark, Preset::HighContrast] {
        let palette = palette_for(preset);
        let lines = render_with_palette(md, 60, &palette);
        assert_eq!(
            (
                find_span(&lines, "inline  code").unwrap().style.fg,
                find_span(&lines, "inline  code").unwrap().style.bg
            ),
            (Color::Rgb(0xa6, 0xad, 0xc8), Color::Default),
            "{preset:?} inline  code"
        );
        assert_eq!(
            find_span(&lines, "hcode").unwrap().style,
            Style::fg(Color::Rgb(0x54, 0xaa, 0xfa)).bold(),
            "{preset:?} hcode inherits heading blue"
        );
        let (Color::Rgb(r, g, b), Color::Rgb(cr, cg, cb)) = (preset.bg(), preset.code_bg()) else {
            panic!("{preset:?} bg/code_bg")
        };
        assert!(
            contrast_ratio((0xa6, 0xad, 0xc8), (r, g, b)) >= 4.5
                && contrast_ratio((0xa6, 0xad, 0xc8), (cr, cg, cb)) >= 4.5
                && contrast_ratio((0x54, 0xaa, 0xfa), (r, g, b)) >= 4.5,
            "{preset:?}"
        );
        assert!(
            lines
                .iter()
                .any(|l| l.text().contains("a b") && !l.text().contains("a  b")),
            "{preset:?} prose collapse"
        );
        for target in ["Heading", "H3 with "] {
            assert_eq!(
                find_span(&lines, target).unwrap().style,
                Style::fg(Color::Rgb(0x54, 0xaa, 0xfa)).bold(),
                "{preset:?} {target}"
            );
        }
        for target in ["• ", "1. "] {
            assert_eq!(
                find_span(&lines, target).unwrap().style,
                Style::fg(palette.inline_code_fg),
                "{preset:?} {target}"
            );
        }
        assert_eq!(
            find_span(&lines, "let").unwrap().style.bg,
            Color::Default,
            "{preset:?}"
        );
    }
    // 2. Light: #5c5f77 code & list markers on Default bg; headings #0b61b8 bold (WCAG AA on bg & code_bg).
    let light = palette_for(Preset::Light);
    assert_eq!(light.light_cyan, Color::Rgb(0x04, 0x78, 0x8c));
    let light_lines = render_with_palette(md, 60, &light);
    assert_eq!(
        (
            find_span(&light_lines, "inline  code").unwrap().style.fg,
            find_span(&light_lines, "inline  code").unwrap().style.bg
        ),
        (Color::Rgb(0x5c, 0x5f, 0x77), Color::Default)
    );
    let (Color::Rgb(lr, lg, lb), Color::Rgb(lcr, lcg, lcb)) =
        (Preset::Light.bg(), Preset::Light.code_bg())
    else {
        panic!("light bg/code_bg must be RGB")
    };
    assert!(
        contrast_ratio((0x5c, 0x5f, 0x77), (lr, lg, lb)) >= 4.5
            && contrast_ratio((0x5c, 0x5f, 0x77), (lcr, lcg, lcb)) >= 4.5
            && contrast_ratio((0x0b, 0x61, 0xb8), (lr, lg, lb)) >= 4.5,
        "light wcag"
    );
    for target in ["Heading", "H3 with "] {
        assert_eq!(
            find_span(&light_lines, target).unwrap().style,
            Style::fg(Color::Rgb(0x0b, 0x61, 0xb8)).bold(),
            "light {target}"
        );
    }
    for target in ["• ", "1. "] {
        assert_eq!(
            find_span(&light_lines, target).unwrap().style,
            Style::fg(light.inline_code_fg),
            "light {target}"
        );
    }
    // 3. ANSI-16: Grey fg + Default bg for code & list markers (preserving spaces inside code), bold Blue for headings, zero RGB leaks.
    let ansi16 = palette_for(Preset::Ansi16);
    let ansi_lines = render_with_palette(md, 60, &ansi16);
    assert_eq!(
        (
            find_span(&ansi_lines, "inline  code").unwrap().style.fg,
            find_span(&ansi_lines, "inline  code").unwrap().style.bg
        ),
        (Color::Grey, Color::Default)
    );
    assert!(
        ansi_lines
            .iter()
            .any(|l| l.text().contains("a b") && !l.text().contains("a  b")),
        "ansi prose collapse"
    );
    for target in ["Heading", "H3 with "] {
        assert_eq!(
            find_span(&ansi_lines, target).unwrap().style,
            Style::fg(Color::Blue).bold(),
            "ansi {target}"
        );
    }
    for target in ["• ", "1. "] {
        assert_eq!(
            find_span(&ansi_lines, target).unwrap().style,
            Style::fg(Color::Grey),
            "ansi {target}"
        );
    }
    for span in ansi_lines.iter().flat_map(|l| &l.0) {
        assert!(
            !matches!(span.style.fg, Color::Rgb(..)) && !matches!(span.style.bg, Color::Rgb(..)),
            "24-bit RGB leaked on ansi16: {span:?}"
        );
    }
    let raw = render("- a\n1. b\n", 40);
    assert_eq!(
        (
            find_span(&raw, "• ").unwrap().style,
            find_span(&raw, "1. ").unwrap().style
        ),
        (Style::fg(Color::Cyan), Style::fg(Color::Cyan))
    );

    // 4. StreamingMarkdownCache with set_palette matches render_with_palette span-for-span across
    //    all 4 presets (including live palette switching).
    let mut cache = StreamingMarkdownCache::new();
    for preset in [
        Preset::Dark,
        Preset::Light,
        Preset::HighContrast,
        Preset::Ansi16,
    ] {
        let palette = palette_for(preset);
        let expected = render_with_palette(md, 60, &palette);
        cache.set_palette(&palette);
        for end in (1..=md.len()).step_by(5) {
            if md.is_char_boundary(end) {
                cache.render_append(&md[..end], 60);
            }
        }
        cache.render_append(md, 60);
        assert_eq!(
            cache.lines(),
            expected.as_slice(),
            "StreamingMarkdownCache mismatch on {preset:?}"
        );
    }
}

#[test]
fn heading_inline_code_and_links_inherit_heading_blue() {
    use crate::test_palettes::{Preset, palette_for};
    let dark = palette_for(Preset::Dark);
    let heading_blue = Color::Rgb(0x54, 0xaa, 0xfa);
    let lines = render_with_palette(
        "## See `src/main.rs` and [docs](https://example.com/d)",
        100,
        &dark,
    );
    for target in ["See ", "src/main.rs", "docs", " (https://example.com/d)"] {
        let sp =
            find_span(&lines, target).unwrap_or_else(|| panic!("missing {target:?} in {lines:?}"));
        assert_eq!(sp.style.fg, heading_blue, "{target:?}: {sp:?}");
    }
    assert!(find_span(&lines, "docs").unwrap().style.underline);
    assert!(find_span(&lines, "src/main.rs").unwrap().style.bold);
}
