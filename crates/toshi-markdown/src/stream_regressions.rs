use super::{StreamingMarkdownCache, render, render_with_palette};
use crate::test_palettes::{Preset, palette_for};

#[test]
fn late_definition_restyles_committed_prose() {
    let mut cache = StreamingMarkdownCache::new();
    let md = "See [docs][ref].\n\nmore\n\n[ref]: https://example.org\n";
    for end in 1..=md.len() {
        assert_eq!(cache.render_append(&md[..end], 50), render(&md[..end], 50));
    }
    assert!(!cache.lines()[0].text().contains("[ref]"));
    assert_eq!(cache.lines()[1].text(), "");
    assert_eq!(cache.lines()[2].text(), "more");
}

#[test]
fn open_tables_remeasure_and_edits_of_truncated_text_invalidate() {
    let md = "Intro\n\n| key | value |\n| --- | --- |\n| a | b |\n| wider | another value |\n";
    let mut cache = StreamingMarkdownCache::new();
    for end in 1..=md.len() {
        assert_eq!(cache.render_append(&md[..end], 48), render(&md[..end], 48));
    }
    let edited = md.replace("Intro", "Other");
    assert_eq!(cache.render(&edited, 48), render(&edited, 48));
}

/// A callout is one block: committing its first line alone would draw the lines below as a plain quote.
#[test]
fn a_streamed_callout_matches_a_full_render_at_every_prefix() {
    let md = "Intro.\n\n> [!NOTE]\n> First line\n>\n> - an item\n> more **words**\n\nBetween.\n\n\
              > [!WARNING] Own title\n> Careful\n> | here\nAfter.\n\n> a plain quote\n> goes on\n\nEnd.\n";
    for with_definition in [false, true] {
        let md = if with_definition {
            format!("[ref]: /u\n\n{md}")
        } else {
            md.to_owned()
        };
        let mut cache = StreamingMarkdownCache::new();
        for end in 1..=md.len() {
            assert_eq!(
                cache.render_append(&md[..end], 50),
                render(&md[..end], 50),
                "at {:?}",
                &md[..end]
            );
        }
        assert!(cache.committed_bytes() > md.find("After").expect("the text after the callouts"));
    }
}

/// Stream `doc`, which starts with a fence, by several chunk sizes, by append and by edit, with and
/// without a palette and a link definition, and compare each step with a full render. `cached` says
/// whether the fence keeps its lines while it is open.
fn assert_open_fence_parity(doc: &str, cached: bool) {
    let light = palette_for(Preset::Light);
    let defined = format!("See [ref].\n\n[ref]: /u\n\n{doc}");
    for doc in [doc, &defined] {
        let fence = doc.find(['`', '~']).expect("a fence");
        let body = fence + doc[fence..].find('\n').expect("a whole opener") + 1;
        for (step, palette) in [1, 2, 3, 7, 16, 41]
            .into_iter()
            .flat_map(|n| [(n, None), (n, Some(&light))])
        {
            let (mut append, mut edit) =
                (StreamingMarkdownCache::new(), StreamingMarkdownCache::new());
            if let Some(palette) = palette {
                append.set_palette(palette);
                edit.set_palette(palette);
            }
            let (mut end, mut closed) = (0, false);
            while end < doc.len() {
                end = doc.ceil_char_boundary(end + step);
                let prefix = &doc[..end];
                let want = palette.map_or_else(
                    || render(prefix, 40),
                    |p| render_with_palette(prefix, 40, p),
                );
                assert_eq!(
                    append.render_append(prefix, 40),
                    want,
                    "append by {step}: {prefix:?}"
                );
                assert_eq!(edit.render(prefix, 40), want, "edit by {step}: {prefix:?}");
                closed |= prefix.contains("\n```\n") || prefix.contains("\n~~~\n");
                if end >= body && !closed {
                    assert_eq!(append.open_fence_cached(), cached, "by {step}: {prefix:?}");
                }
            }
        }
    }
}

#[test]
fn an_open_fence_shows_its_title_as_a_full_render_does() {
    for opener in [
        "```rust title=src/lib.rs",
        "```rust title=\"src/a file.rs\"",
        "```Rust src/lib.rs",
        "  ~~~ts filename='a&amp;b.ts'",
        "```c\\+\\+ x\\_y.cpp",
        "```rust {1,2}",
        "```",
    ] {
        let close = if opener.contains('~') { "~~~" } else { "```" };
        assert_open_fence_parity(
            &format!("{opener}\nlet x = 1;\n\nfn y() {{}}\n{close}\nAfter.\n"),
            true,
        );
    }
    let mut cache = StreamingMarkdownCache::new();
    let lines = cache.render_append("```rust title=src/lib.rs\nlet x", 40);
    assert_eq!(lines[0].text(), "┌─ rust · src/lib.rs");
}

/// The lines below an opened comment or string are part of it, and what a line still being written
/// seems to open (`/*` before its `*/` arrives) is not kept for the next one.
#[test]
fn an_open_fence_carries_highlighting_from_line_to_line() {
    for (lang, code) in [
        (
            "rust",
            "let a = 1; /* one\nlet b = 2;\n/* nested */ still\n*/ let c = 3;\nlet d = 4; /* e */ let f = 5;\nlet g = 6;\n",
        ),
        (
            "rust",
            "let s = r#\"one\nlet b = \"2\";\nend\"#; let c = 3;\nlet t = r\"d\"; let e = 4;\nlet g = 6;\n",
        ),
        (
            "python",
            "def f():\n    \"\"\"Doc\n    return 1\n    \"\"\"\n    return \"\"\"x\"\"\" + y\nreturn 2\n",
        ),
    ] {
        assert_open_fence_parity(&format!("```{lang}\n{code}```\nAfter.\n"), true);
        assert_open_fence_parity(&format!("```{lang}\n{code}").replace('\n', "\r\n"), true);
    }
    // The comment does carry: the same line reads otherwise outside of it.
    let mut cache = StreamingMarkdownCache::new();
    cache.render_append("```rust\n/* open\n", 40);
    let inside = cache.render_append("```rust\n/* open\nlet b = 2;\n", 40)[2].clone();
    assert_ne!(inside, render("```rust\nlet b = 2;\n", 40)[1]);
}

#[test]
fn an_open_tree_fence_realigns_with_every_line() {
    let tree = "```tree\nsrc/  # code\n├── main.rs # entry\n└── a_much_longer_name.rs # rest\n```\nAfter.\n";
    assert_open_fence_parity(tree, false);
}

#[test]
fn lines_added_to_an_open_fence_fit_a_light_background() {
    let light = palette_for(Preset::Light);
    let mut cache = StreamingMarkdownCache::new();
    cache.set_palette(&light);
    let mut doc = String::from("```rust\n");
    cache.render_append(&doc, 40);
    for line in ["let a = \"b\";\n", "// words\n", "let c = 42"] {
        doc.push_str(line);
        assert_eq!(
            cache.render_append(&doc, 40),
            render_with_palette(&doc, 40, &light),
            "{doc:?}"
        );
        assert!(cache.open_fence_cached());
    }
    // The light palette does change these colors.
    assert_ne!(cache.lines(), render(&doc, 40));
}
