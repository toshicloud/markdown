//! Tests of the streaming-tail healer: what it holds back, what it completes, what it leaves alone,
//! and that a settled reply is drawn verbatim.

use std::borrow::Cow;

use super::heal::{HealMemory, heal_streaming_tail};
use super::{StreamingMarkdownCache, render};
use crate::types::Line;

fn heal(tail: &str) -> String {
    heal_streaming_tail(tail, &mut HealMemory::default()).into_owned()
}

fn assert_heals(cases: &[(&str, &str)]) {
    for (tail, healed) in cases {
        assert_eq!(heal(tail), *healed, "healing {tail:?}");
    }
}

/// `tails` that must come back as they are, borrowed.
fn assert_untouched(tails: &[&str]) {
    for tail in tails {
        let healed = heal_streaming_tail(tail, &mut HealMemory::default());
        assert!(matches!(healed, Cow::Borrowed(_)), "{tail:?} was copied");
        assert_eq!(healed, *tail);
    }
}

fn text(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::text).collect()
}

#[test]
fn clean_text_is_borrowed() {
    assert_untouched(&[
        "",
        "Plain words.",
        "Closed **bold**, *it*, ~~no~~, `code` and [a](https://x.y/z_1).",
        "A paragraph\nof two lines\n",
        "# Heading\n\nText",
        "- [x] done\n- [ ] not yet",
        "| a | b |\n| --- | --- |\n| 1 | 2 |\n",
        "> [!NOTE]",
        "> a quote",
        "Costs 5 * 3 and 2 ** 8 dollars",
        "\u{4f60}\u{597d} \u{1f600} caf\u{e9}",
    ]);
}

#[test]
fn a_partial_table_row_is_held_back() {
    let table = "| a | b |\n| --- | --- |\n| 1 | 2 |";
    for row in ["\n|", "\n| 3", "\n| 3 | 4", "\n| 3 | 4 |", "\n| **3"] {
        assert_eq!(heal(&format!("{table}{row}")), table);
    }
    let whole = format!("{table}\n| 3 | 4 |\n");
    assert_untouched(&[&whole]);
    // Under no table, a line that starts with a pipe is prose.
    assert_untouched(&["words\n| not a table", "| a header"]);
}

#[test]
fn a_long_table_is_not_walked_again_for_every_token() {
    let mut mem = HealMemory::default();
    let mut tail = String::from("| a |\n|---|\n");
    for n in 0..200 {
        tail.push_str(&format!("| {n} |\n"));
    }
    let rows = tail.trim_end().len();
    assert_eq!(
        heal_streaming_tail(&format!("{tail}| x"), &mut mem).len(),
        rows
    );
    // The memory alone now says that a row belongs to the table: with its delimiter row overwritten
    // by one that is none, a walk up to it would find no table.
    let forgotten = tail.replacen("|---|", "|xxx|", 1);
    assert_eq!(
        heal_streaming_tail(&format!("{forgotten}| xy"), &mut mem).len(),
        rows
    );
    assert_eq!(
        heal(&format!("{forgotten}| xy")).len(),
        rows + "\n| xy".len()
    );
}

#[test]
fn a_partial_delimiter_row_is_held_back() {
    assert_heals(&[
        ("| a | b |\n|", "| a | b |\n"),
        ("| a | b |\n|--", "| a | b |\n"),
        ("| a | b |\n| --- | -", "| a | b |\n"),
        ("| a | b |\n| :---: | ---: |", "| a | b |\n"),
        ("a | b\n--- | -", "a | b\n"),
    ]);
    assert_untouched(&["| a | b |\n| --- | --- |\n", "no header here\n| - | words"]);
}

#[test]
fn a_partial_alert_marker_is_held_back() {
    assert_heals(&[
        ("> [", ""),
        ("> [!", ""),
        ("> [!WARN", ""),
        ("Text\n\n> [!WARN", "Text\n\n"),
        ("> quote\n> [!NO", "> quote\n"),
    ]);
    assert_untouched(&["> [!WARNING]", "> [!WARNING]\n> Careful", "> [link"]);
}

#[test]
fn a_bare_block_marker_is_held_back() {
    for marker in [
        "-", "- ", "*", "+", "#", "##", "###### ", "12.", "3)", ">", "> ", "---", "===", "- [",
        "- [ ", "- [x", "- [x]", "1. [ ]", "> -", "  -", "**",
    ] {
        assert_eq!(heal(marker), "", "{marker:?}");
        assert_eq!(heal(&format!("Text\n\n{marker}")), "Text\n\n", "{marker:?}");
    }
    assert_untouched(&["- a", "# T", "12. a", "- [link", "> a", "#hashtag"]);
}

#[test]
fn a_dash_under_a_paragraph_never_flashes_it_as_a_heading() {
    let mut cache = StreamingMarkdownCache::new();
    let doc = "Three things to do:\n- first\n- second\n";
    let paragraph = render("Three things to do:", 60);
    for end in 1..=doc.len() {
        let lines = cache.render_append_streaming(&doc[..end], 60, true);
        if end >= "Three things to do:".len() {
            assert_eq!(lines[0], paragraph[0], "at {:?}", &doc[..end]);
        }
    }
    // Verbatim, the same prefix is a setext heading.
    assert_ne!(render("Three things to do:\n-", 60), paragraph);
}

#[test]
fn open_emphasis_is_closed_last_opened_first() {
    assert_heals(&[
        ("A **bold", "A **bold**"),
        ("A **bold\n", "A **bold**\n"),
        ("A **bold ", "A **bold** "),
        ("An *it", "An *it*"),
        ("An _it", "An _it_"),
        ("A ~~gone", "A ~~gone~~"),
        ("A **bold and *both", "A **bold and *both***"),
        ("A ***both", "A ***both***"),
        // A closing run half typed.
        ("A **bold*", "A **bold**"),
        ("A ~~gone~", "A ~~gone~~"),
        // An opening run with nothing after it yet.
        ("A **", "A "),
        ("A **bold** and **", "A **bold** and "),
        // A dangling backslash would take the first closer for its character.
        ("A **bold\\", "A **bold**"),
        // Only the last paragraph, item, heading or cell is completed.
        ("Left **open\n\nA *new", "Left **open\n\nA *new*"),
        ("- one **open\n- two *it", "- one **open\n- two *it*"),
        ("# Head **open\ntext", "# Head **open\ntext"),
        ("| **a | b *c", "| **a | b *c*"),
    ]);
}

#[test]
fn literal_signs_are_never_completed() {
    assert_untouched(&[
        "All *.ts files",
        "All **/*.rs files",
        "It is 2*3 here",
        "A foo_bar name",
        "Go to https://x/_next now",
        "Go to https://x/_next/a",
        "A list of a, *, b",
        "So \\*not this",
        "Quoted \"*\" sign",
        "A mismatched* closer",
    ]);
    // Emphasis around them still closes.
    assert_heals(&[
        ("**All *.ts files", "**All *.ts files**"),
        ("**Is 2*3", "**Is 2*3**"),
        ("*a foo_bar", "*a foo_bar*"),
    ]);
}

#[test]
fn open_code_spans_are_closed_with_their_own_backticks() {
    assert_heals(&[
        ("Run `cargo", "Run `cargo`"),
        ("Run ``a ` b", "Run ``a ` b``"),
        ("Run ``a`` and ``b`", "Run ``a`` and ``b``"),
        ("Run `", "Run "),
        ("Run ``", "Run "),
        ("**Run `a", "**Run `a`**"),
        // What is in the code is not completed.
        ("Run `a **b [c](d", "Run `a **b [c](d`"),
    ]);
    assert_untouched(&["Run `a **b`", "Run `*` now"]);
}

#[test]
fn links_are_closed_and_images_wait() {
    assert_heals(&[
        ("See [docs](https://ex", "See [docs](https://ex)"),
        ("See [docs](", "See [docs]()"),
        ("See [a](https://x/b_(c", "See [a](https://x/b_(c))"),
        ("See [a](<https://x y", "See [a](<https://x y>)"),
        ("See [a](https://x \"a ti", "See [a](https://x)"),
        ("See [a](https://x \"title\"", "See [a](https://x)"),
        ("**See [a](https://x", "**See [a](https://x)**"),
        ("See [**a](https://x", "See [**a](https://x)"),
        ("See ![al", "See "),
        ("See ![alt]", "See "),
        ("See ![alt](partial", "See "),
        ("See [![alt](partial", "See "),
        ("See [![alt](src)", "See ![alt](src)"),
        ("See [![alt](src)]", "See ![alt](src)"),
        ("See [![alt](src)](hr", "See [![alt](src)](hr)"),
        ("- ![alt", ""),
    ]);
    let nested = |depth: usize| format!("[a](x{}", "(".repeat(depth));
    assert_eq!(
        heal(&nested(32)),
        format!("{}{}", nested(32), ")".repeat(33))
    );
    let (deep, prose) = (nested(33), "See [a](b c) and [d");
    assert_untouched(&[&deep, prose, "See ![alt](src)", "Wait ! [a]"]);
}

#[test]
fn emphasis_in_a_cut_image_or_a_link_does_not_leave_it() {
    assert_heals(&[
        // The run closed inside the image is open again, and the one opened there is gone.
        ("**Bold ![alt** _more", "**Bold** "),
        ("**Bold [![alt** _more", "**Bold** "),
        ("**Bold ![alt** _more_ ~~x", "**Bold** "),
        ("**a *b ![alt* _c** ~~d", "**a *b*** "),
        ("**a ![b** _c ![d_ ~~e", "**a** "),
        ("**Bold ![alt** _more](sr", "**Bold** "),
        ("See ![alt **a** _b", "See "),
        ("**![alt** _more", ""),
        ("**a [b** _c](u) d", "**a [b** _c](u) d**"),
        ("**a [b** _c](u", "**a [b** _c](u)**"),
        ("**a ![b** _c](u) d", "**a ![b** _c](u) d**"),
    ]);
}

#[test]
fn any_mix_of_inline_marks_is_healed_without_a_panic() {
    const PIECES: &[&str] = &[
        "**",
        "*",
        "_",
        "~~",
        "~",
        "`",
        "``",
        "[",
        "![",
        "[![",
        "]",
        "](",
        "](u)",
        ")",
        "(",
        "<",
        ">",
        "\\",
        "\"",
        " ",
        " ",
        " ",
        "\n",
        "a",
        "b",
        "2",
        "\u{e9}",
        "\u{1f600}",
        "://",
        "|",
        "- ",
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..20_000 {
        let mut tail = String::new();
        for _ in 0..12 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            tail.push_str(PIECES[(state >> 33) as usize % PIECES.len()]);
        }
        if let Cow::Borrowed(kept) = heal_streaming_tail(&tail, &mut HealMemory::default()) {
            assert!(tail.starts_with(kept), "{tail:?} was healed to {kept:?}");
        }
    }
}

#[test]
fn code_is_never_healed() {
    assert_untouched(&[
        "```py",
        "```\n**a",
        "```\n| a |\n|---|\n| b",
        "~~~\n-",
        "> ```\n> **a",
        "- ```sh\n  ls *",
        "```\n`` `",
        "```\n```not a close\n-",
        "text\n\n    let a = *b",
    ]);
    // A closed fence is behind it, and so is a quoted one the quote ended.
    assert_heals(&[
        ("```\n**a\n```\n**b", "```\n**a\n```\n**b**"),
        ("> ```\n> x\n\n**b", "> ```\n> x\n\n**b**"),
    ]);
}

#[test]
fn memory_gives_the_same_answer_as_reading_the_whole_tail() {
    let doc = "Intro **bold** text\n| a | b |\n|---|---|\n| 1 | *2* |\n| 3 | 4 |\n\n```sh\nls *\n| x\n```\n\
               > ```\n> a\n\nEnd ![i](s) of `it`, [a](b \"c\") *.ts\n- [x] done \u{1f600}\n";
    let mut mem = HealMemory::default();
    for (end, _) in doc.char_indices().skip(1).chain([(doc.len(), ' ')]) {
        let tail = &doc[..end];
        assert_eq!(
            heal_streaming_tail(tail, &mut mem),
            heal(tail),
            "at {tail:?}"
        );
    }
}

const REPLY: &str = "Intro **bold\nacross** lines\n\n- a *b\n- ![x](y)\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n\
    > [!NOTE]\n> See [ref] `co de`\n\n```rust\nlet a = **b;\n```\n\n[ref]: /url_a \"t\"\n\nLast [ref] **word";

#[test]
fn a_settled_reply_is_verbatim_at_every_prefix() {
    for (end, _) in REPLY.char_indices().skip(1).chain([(REPLY.len(), ' ')]) {
        let prefix = &REPLY[..end];
        let expected = render(prefix, 40);

        let mut cache = StreamingMarkdownCache::new();
        for start in (1..end)
            .step_by(7)
            .filter(|&at| prefix.is_char_boundary(at))
        {
            cache.render_append_streaming(&prefix[..start], 40, true);
        }
        cache.render_append_streaming(prefix, 40, true);
        // The turn may end with the reply still the last entry, or be followed by another entry.
        assert_eq!(cache.clone().take_lines(), expected, "taken at {prefix:?}");
        assert_eq!(
            cache.render_append_streaming(prefix, 40, false),
            expected,
            "at {prefix:?}"
        );

        let mut truncated = StreamingMarkdownCache::new();
        truncated.render_streaming(prefix, 40, true);
        assert_eq!(
            truncated.render_streaming(prefix, 40, false),
            expected,
            "at {prefix:?}"
        );
    }
}

#[test]
fn the_cache_heals_only_while_streaming() {
    let mut cache = StreamingMarkdownCache::new();
    let doc = "Kept **open\n\nSome **bold";
    let healed = render("Kept **open\n\nSome **bold**", 40);
    assert_eq!(
        cache.render_append_streaming(doc, 40, true),
        healed,
        "committed text is verbatim"
    );
    assert_eq!(cache.render_append(doc, 40), render(doc, 40));
    assert_eq!(cache.render_append_streaming(doc, 40, true), healed);
    assert_eq!(cache.render_streaming(doc, 40, true), healed);
    // With definitions in the document too.
    let doc = "[a]: /b\n\nSee [a] **now";
    assert_eq!(
        text(cache.render_append_streaming(doc, 40, true)),
        text(&render("[a]: /b\n\nSee [a] **now**", 40))
    );
}
