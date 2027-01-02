use super::*;
use crate::test_palettes::{Preset, palette_for};
use crate::types::Line;
use crate::types::contrast_ratio;
use crate::{StreamingMarkdownCache, render, render_with_palette};

fn line_texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::text).collect()
}

fn find_span<'a>(lines: &'a [Line], needle: &str) -> Option<&'a Span> {
    lines
        .iter()
        .flat_map(|l| l.0.iter())
        .find(|s| s.text.contains(needle))
}

#[test]
fn branch_and_pr_classification_rules_and_false_positives() {
    for main in ["main", "master", "origin/main", "origin/master"] {
        assert_eq!(classify_branch(main), Some(BadgeKind::Main), "{main}");
    }
    for rel in ["release/v1.2.3", "release/0.1", "hotfix/login-500"] {
        assert_eq!(classify_branch(rel), Some(BadgeKind::Release), "{rel}");
    }
    let docs_branch = "docs/guide".to_owned();
    let docs_file = "docs/readme.md".to_owned();
    for topic in [
        "develop",
        "feat/a/b",
        "feature/x",
        "fix/bug-1",
        "bugfix/npe",
        "chore/deps",
        docs_branch.as_str(),
        "refactor/core",
        "perf/cache",
        "test/unit",
        "ci/matrix",
        "build/linux",
        "revert/pr-9",
        "origin/feat/foo",
        "feat/v1.2-rc1",
    ] {
        assert_eq!(classify_branch(topic), Some(BadgeKind::Topic), "{topic}");
    }
    // File paths, unsafe chars, invalid boundaries, and bare tokens stay unbadged.
    for reject in [
        docs_file.as_str(),
        "test/foo.rs",
        "build/out.log",
        "feat/x.json",
        "feat/a.b.c.tsx",
        "feat/",
        "feat/-bad",
        "feat/bad-",
        "feat/a..b",
        "feat/a//b",
        "feat/a:1",
        "feat/a?b",
        "feat/a*b",
        "feat/[a]",
        "feat/a~1",
        "feat/a^2",
        "feat/a@b",
        "feat/a\\b",
        "feat/has space",
        "src/lib.rs",
        "unknown/branch",
    ] {
        assert_eq!(classify_branch(reject), None, "should reject {reject:?}");
    }
    let too_long = format!("feat/{}", "a".repeat(121));
    assert_eq!(classify_branch(&too_long), None);

    // PR URL parsing.
    assert_eq!(
        pr_number_from_url("https://github.com/org/repo/pull/1927"),
        Some("1927")
    );
    assert_eq!(
        pr_number_from_url("http://github.com/org/repo/pull/42/?tab=checks#top"),
        Some("42")
    );
    assert_eq!(
        pr_number_from_url("https://gitlab.com/g/p/-/merge_requests/1234567"),
        Some("1234567")
    );
    for bad_url in [
        "ftp://github.com/org/repo/pull/12",
        "https://github.com/org/repo/pull/12345678",
        "https://github.com/org/repo/pull/12/files",
        "https://github.com/org/repo/issues/12",
        "https://example.com/notpull/12",
        "https://github.com",
    ] {
        assert_eq!(pr_number_from_url(bad_url), None, "{bad_url}");
    }
}

#[test]
fn dark_light_and_high_contrast_badges_meet_wcag_and_ansi16_has_no_rgb_or_caps() {
    let dark = palette_for(Preset::Dark);
    let light = palette_for(Preset::Light);
    let hc = palette_for(Preset::HighContrast);
    let ansi = palette_for(Preset::Ansi16);

    let docs_file = "docs/readme.md".to_owned();
    let md = format!(
        "Branches: `main` `release/v1.2.3` `feat/a/b` and PR #1927 with `PR #42` plus #9999 and `{docs_file}`."
    );
    let md = md.as_str();

    const CAP_LEFT: char = '\u{e0b6}';
    const CAP_RIGHT: char = '\u{e0b4}';
    for preset in [Preset::Dark, Preset::HighContrast] {
        let pal = palette_for(preset);
        let lines = render_with_palette(md, 200, &pal);
        let text = line_texts(&lines).join("\n");
        assert!(
            !text.contains(CAP_LEFT) && !text.contains(CAP_RIGHT),
            "no rounded caps: {text}"
        );
        assert!(
            text.contains(&format!("{ICON_BRANCH_NERD}{NBSP}main")),
            "{text}"
        );
        assert!(
            text.contains(&format!("{ICON_BRANCH_NERD}{NBSP}release/v1.2.3")),
            "{text}"
        );
        assert!(
            text.contains(&format!("{ICON_BRANCH_NERD}{NBSP}feat/a/b")),
            "{text}"
        );
        assert!(
            text.contains(&format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1927")),
            "{text}"
        );
        assert!(
            text.contains(&format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#42")),
            "{text}"
        );
        assert!(
            !text.contains(&format!("{NBSP}#9999")),
            "bare #9999 must not badge: {text}"
        );
        assert!(find_span(&lines, &docs_file).unwrap().style.underline);

        for (needle, expected_fg) in [
            ("main", Color::Rgb(0x89, 0xb4, 0xfa)),
            ("release/v1.2.3", Color::Rgb(0xf5, 0xd0, 0x8a)),
            ("feat/a/b", Color::Rgb(0xd2, 0xb4, 0xfc)),
            ("PR\u{00a0}#1927", Color::Rgb(0x89, 0xb4, 0xfa)),
        ] {
            let span = find_span(&lines, needle).unwrap();
            assert_eq!(span.style, Style::fg(expected_fg), "{preset:?} {needle}");
        }

        for kind in [
            BadgeKind::Main,
            BadgeKind::Release,
            BadgeKind::Topic,
            BadgeKind::Pr,
        ] {
            let (_, Color::Rgb(fr, fg, fb)) = badge_style(kind, BadgeTheme::from_palette(&pal))
            else {
                panic!("rgb badge")
            };
            assert!(
                contrast_ratio((fr, fg, fb), (0x1e, 0x1e, 0x2e)) >= 4.5,
                "{preset:?} {kind:?} fg vs dark bg"
            );
        }
    }

    // Light uses plain colored icon+label spans (no pill background) with WCAG AA+ contrast.
    let light_lines = render_with_palette(md, 200, &light);
    let light_body = find_span(&light_lines, "main").unwrap();
    assert_eq!(
        (light_body.style.fg, light_body.style.bg),
        (Color::Rgb(0x18, 0x49, 0xa9), Color::Default)
    );
    for kind in [
        BadgeKind::Main,
        BadgeKind::Release,
        BadgeKind::Topic,
        BadgeKind::Pr,
    ] {
        let (_, Color::Rgb(fr, fg, fb)) = badge_style(kind, BadgeTheme::from_palette(&light))
        else {
            panic!("rgb badge")
        };
        assert!(
            contrast_ratio((fr, fg, fb), (0xef, 0xf1, 0xf5)) >= 4.5,
            "light {kind:?} fg vs light bg"
        );
    }

    // Ansi16 has zero RGB, zero Powerline caps, and fallback icons.
    let ansi_lines = render_with_palette(md, 200, &ansi);
    let ansi_text = line_texts(&ansi_lines).join("\n");
    assert!(
        ansi_text.contains(&format!("[{ICON_BRANCH_FALLBACK}{NBSP}main]")),
        "{ansi_text}"
    );
    assert!(
        ansi_text.contains(&format!("[{ICON_BRANCH_FALLBACK}{NBSP}PR{NBSP}#1927]")),
        "{ansi_text}"
    );
    assert!(
        !ansi_text.contains(CAP_LEFT) && !ansi_text.contains(CAP_RIGHT),
        "{ansi_text}"
    );
    for sp in ansi_lines.iter().flat_map(|l| &l.0) {
        assert!(
            !matches!(sp.style.fg, Color::Rgb(..)) && !matches!(sp.style.bg, Color::Rgb(..)),
            "RGB leaked on Ansi16: {sp:?}"
        );
        assert_eq!(sp.style.bg, Color::Default, "no solid bg on Ansi16: {sp:?}");
    }
    assert_eq!(
        find_span(&ansi_lines, "release/v1.2.3").unwrap().style,
        Style::fg(Color::Yellow)
    );
    assert_eq!(
        find_span(&ansi_lines, "feat/a/b").unwrap().style,
        Style::fg(Color::Magenta)
    );
    assert_eq!(
        find_span(&ansi_lines, "PR\u{00a0}#1927").unwrap().style,
        Style::fg(Color::Blue)
    );
    assert_eq!(
        find_span(&ansi_lines, "main").unwrap().style,
        Style::fg(Color::Blue)
    );

    // Unpaletted render leaves text and inline code untouched.
    let unpaletted = line_texts(&render(md, 200)).join("\n");
    assert!(!unpaletted.contains(CAP_LEFT) && !unpaletted.contains(ICON_BRANCH_FALLBACK));
    assert!(unpaletted.contains("PR #1927") && unpaletted.contains("feat/a/b"));
    let _ = (dark, hc);
}

#[test]
fn pr_links_headings_boundaries_and_code_blocks_behave_strictly() {
    let pal = palette_for(Preset::Dark);
    let md = "\
# PR #101 Heading

[PR #1927](https://github.com/toshicloud/agent/pull/1927) [#1928](https://github.com/toshicloud/agent/pull/1928) [https://github.com/toshicloud/agent/pull/1929](https://github.com/toshicloud/agent/pull/1929) [see the pull request notes](https://github.com/toshicloud/agent/pull/1930) [PR #1931](https://github.com/toshicloud/agent/pull/9999)

Prose: (PR #12), NOTPR #13, FOO_PR #14, PR #15a, PR #16_x, PR #12345678, PR #17.

```text
PR #88 inside code fence
```";
    let lines = render_with_palette(md, 200, &pal);
    let text = line_texts(&lines).join("\n");

    // Heading and code fence must NOT badge PR #xxx.
    assert!(text.contains("PR #101 Heading") && !text.contains("PR\u{00a0}#101"));
    assert!(text.contains("PR #88 inside code fence") && !text.contains("PR\u{00a0}#88"));

    // Matching PR links convert; URL suffix preserved except when label == URL.
    assert!(
        text.contains(&format!(
            "PR{NBSP}#1927 (https://github.com/toshicloud/agent/pull/1927)"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "PR{NBSP}#1928 (https://github.com/toshicloud/agent/pull/1928)"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!("PR{NBSP}#1929"))
            && !text.contains("(https://github.com/toshicloud/agent/pull/1929)"),
        "{text}"
    );

    // Custom prose label and mismatched PR digits remain regular underlined links.
    assert!(text.contains("see the pull request notes") && !text.contains("PR\u{00a0}#1930"));
    assert!(text.contains("PR #1931") && !text.contains("PR\u{00a0}#9999"));

    // Word-boundary and digit-length checks in prose.
    for bad in [
        "NOTPR #13",
        "FOO_PR #14",
        "PR #15a",
        "PR #16_x",
        "PR #12345678",
    ] {
        assert!(text.contains(bad), "expected unbadged {bad:?} in {text}");
    }
    assert!(
        !text.contains("(PR #12") && text.contains(&format!("({ICON_PR_NERD}{NBSP}PR{NBSP}#12),"))
    );
    assert!(text.contains(&format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#17.")));

    // Streaming parity matches full render.
    let mut cache = StreamingMarkdownCache::new();
    cache.set_palette(&pal);
    for end in 1..=md.len() {
        if md.is_char_boundary(end) {
            assert_eq!(
                cache.render_append(&md[..end], 120),
                render_with_palette(&md[..end], 120, &pal)
            );
        }
    }
}

#[test]
fn capsules_never_split_across_wrapped_lines() {
    let pal = palette_for(Preset::Dark);
    let md = "prefix words here feat/long-branch `feat/long-branch` and PR #1927 end";
    let expected_branch = format!("{ICON_BRANCH_NERD}{NBSP}feat/long-branch");
    let expected_pr = format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1927");
    for width in [20, 24, 28, 32, 40] {
        let lines = render_with_palette(md, width, &pal);
        let texts = line_texts(&lines);
        assert!(
            texts.iter().any(|l| l.contains(&expected_branch)),
            "branch pill split at width {width}: {texts:?}"
        );
        assert!(
            texts.iter().any(|l| l.contains(&expected_pr)),
            "PR pill split at width {width}: {texts:?}"
        );
    }
}

#[test]
fn bare_urls_in_prose_are_blue_underlined_and_trim_trailing_punctuation() {
    let md = "See https://example.com/pull/1920. Also (https://example.com/pull/1921), http://example.com/a, https://en.wikipedia.org/wiki/Rust_(lang), https://, foohttps://example.com/no, and PR #1920 at https://example.com/org/repo/pull/1920.";

    for preset in [
        Preset::Dark,
        Preset::HighContrast,
        Preset::Light,
        Preset::Ansi16,
    ] {
        let pal = palette_for(preset);
        let lines = render_with_palette(md, 300, &pal);
        let expected = Style::fg(pal.link_fg).underline();
        for url in [
            "https://example.com/pull/1920",
            "https://example.com/pull/1921",
            "http://example.com/a",
            "https://en.wikipedia.org/wiki/Rust_(lang)",
            "https://example.com/org/repo/pull/1920",
        ] {
            let sp = find_span(&lines, url).unwrap_or_else(|| panic!("{preset:?} missing {url}"));
            assert_eq!(
                sp.text.as_ref(),
                url,
                "{preset:?} trimmed {url}: {:?}",
                sp.text
            );
            assert_eq!(sp.style, expected, "{preset:?} style {url}");
        }
        // Invalid / adjacent URLs stay plain text.
        let plain_https = find_span(&lines, "https://,").expect("plain https://");
        assert!(
            !plain_https.style.underline,
            "{preset:?} bare https:// must not underline"
        );
        let plain_foo = find_span(&lines, "foohttps://example.com/no").expect("foohttps");
        assert!(
            !plain_foo.style.underline,
            "{preset:?} foohttps:// must not underline"
        );
        // PR capsule coexists with underlined URL in the same sentence.
        assert!(
            find_span(&lines, "PR\u{00a0}#1920").is_some(),
            "{preset:?} missing PR capsule"
        );
        if preset == Preset::Ansi16 {
            for sp in lines.iter().flat_map(|l| &l.0) {
                assert!(
                    !matches!(sp.style.fg, Color::Rgb(..))
                        && !matches!(sp.style.bg, Color::Rgb(..)),
                    "RGB leaked on Ansi16: {sp:?}"
                );
            }
        }
    }

    // Exact punctuation exclusion check.
    let dark = palette_for(Preset::Dark);
    let punct = render_with_palette(
        "See https://example.com/p. (https://example.com/q)",
        120,
        &dark,
    );
    let spans: Vec<&Span> = punct.iter().flat_map(|l| l.0.iter()).collect();
    assert!(
        spans
            .iter()
            .any(|s| s.text.as_ref() == "https://example.com/p" && s.style.underline)
    );
    assert!(
        spans
            .iter()
            .any(|s| s.text.as_ref() == ". (" && !s.style.underline)
    );
    assert!(
        spans
            .iter()
            .any(|s| s.text.as_ref() == "https://example.com/q" && s.style.underline)
    );
    assert!(
        spans
            .iter()
            .any(|s| s.text.as_ref() == ")" && !s.style.underline)
    );

    // Headings keep URLs un-processed by prose scanner.
    let heading = render_with_palette("# See https://example.com/h", 120, &dark);
    assert!(!heading.iter().flat_map(|l| &l.0).any(|s| s.style.underline));

    // Streaming parity matches full render.
    let mut cache = StreamingMarkdownCache::new();
    cache.set_palette(&dark);
    for end in 1..=md.len() {
        if md.is_char_boundary(end) {
            assert_eq!(
                cache.render_append(&md[..end], 120),
                render_with_palette(&md[..end], 120, &dark)
            );
        }
    }

    // Unpaletted render leaves bare URLs plain.
    let raw = render(md, 300);
    assert!(!raw.iter().flat_map(|l| &l.0).any(|s| s.style.underline));
}

#[test]
fn soft_grey_links_wcag_and_heading_single_blank_line_with_streaming_parity() {
    let link_md = "[Docs](https://example.com) and https://example.org and `src/lib.rs` with `foo_bar` and\n\n- item";
    for (preset, expected_fg) in [
        (Preset::Dark, Color::Rgb(0xa6, 0xad, 0xc8)),
        (Preset::HighContrast, Color::Rgb(0xa6, 0xad, 0xc8)),
        (Preset::Light, Color::Rgb(0x5c, 0x5f, 0x77)),
        (Preset::Ansi16, Color::Grey),
    ] {
        let pal = palette_for(preset);
        assert_eq!(pal.link_fg, expected_fg, "{preset:?}");
        assert_eq!(
            pal.link_fg, pal.inline_code_fg,
            "{preset:?} link_fg == inline_code_fg"
        );
        if preset != Preset::Ansi16 {
            let (Color::Rgb(fr, fg, fb), Color::Rgb(br, bg, bb), Color::Rgb(cr, cg, cb)) =
                (pal.link_fg, preset.bg(), preset.code_bg())
            else {
                panic!("{preset:?} link_fg, bg, and code_bg must be RGB");
            };
            assert!(
                contrast_ratio((fr, fg, fb), (br, bg, bb)) >= 4.5,
                "{preset:?} link_fg on bg"
            );
            assert!(
                contrast_ratio((fr, fg, fb), (cr, cg, cb)) >= 4.5,
                "{preset:?} link_fg on code_bg"
            );
        }
        let lines = render_with_palette(link_md, 120, &pal);
        let link_style = Style::fg(pal.link_fg).underline();
        for target in ["Docs", "https://example.org", "src/lib.rs"] {
            assert_eq!(
                find_span(&lines, target).unwrap().style,
                link_style,
                "{preset:?} {target}"
            );
        }
        assert_eq!(
            find_span(&lines, "foo_bar").unwrap().style,
            Style::fg(pal.inline_code_fg)
        );
        assert_eq!(
            find_span(&lines, "• ").unwrap().style,
            Style::fg(pal.inline_code_fg)
        );
    }

    // Heading gap: single blank line whether input omits or includes one; no trailing blank line.
    let dark = palette_for(Preset::Dark);
    assert_eq!(
        line_texts(&render_with_palette("### Heading", 60, &dark)),
        vec!["Heading"]
    );
    assert_eq!(
        line_texts(&render_with_palette("### Heading\n", 60, &dark)),
        vec!["Heading"]
    );
    for md in ["### Heading\nParagraph", "### Heading\n\nParagraph"] {
        assert_eq!(
            line_texts(&render_with_palette(md, 60, &dark)),
            vec!["Heading", "", "Paragraph"]
        );
        let mut cache = StreamingMarkdownCache::new();
        cache.set_palette(&dark);
        for end in 1..=md.len() {
            if md.is_char_boundary(end) {
                assert_eq!(
                    cache.render_append(&md[..end], 60),
                    render_with_palette(&md[..end], 60, &dark),
                    "heading streaming parity {md:?} at {end}"
                );
            }
        }
    }
}

#[test]
fn split_pr_badges_across_inline_formatting_and_code() {
    let dark = palette_for(Preset::Dark);
    let url = "https://github.com/example/repo/pull/1941";
    let md = format!("Opened PR **#1941**: {url}");
    let lines = render_with_palette(&md, 160, &dark);
    let pr_body = find_span(&lines, &format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1941"))
        .expect("PR badge for bold #1941");
    assert_eq!(pr_body.style, Style::fg(Color::Rgb(0x89, 0xb4, 0xfa)));
    let link_span = find_span(&lines, url).expect("URL link span");
    assert_eq!(link_span.style, Style::fg(dark.link_fg).underline());
    assert!(
        line_texts(&lines)[0].contains("Opened "),
        "{:?}",
        line_texts(&lines)
    );
    assert!(
        !line_texts(&lines)[0].contains("Opened PR "),
        "{:?}",
        line_texts(&lines)
    );

    // Bold with trailing colon preserves colon in bold, italic, inline code, and NBSP prefix.
    for (input, expected_text) in [
        (
            "PR **#1941:**",
            format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1941:"),
        ),
        ("PR *#1941*", format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1941")),
        ("PR `#1941`", format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1941")),
        (
            "PR\u{00a0}**#1941**",
            format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1941"),
        ),
    ] {
        let rendered = render_with_palette(input, 120, &dark);
        assert_eq!(line_texts(&rendered), vec![expected_text], "{input:?}");
    }
    let bold_colon = render_with_palette("PR **#1941:**", 120, &dark);
    assert!(find_span(&bold_colon, ":").expect("colon").style.bold);

    // Ansi16 emits fallback badge with no RGB.
    let ansi = palette_for(Preset::Ansi16);
    let ansi_lines = render_with_palette("Opened PR **#1941**", 120, &ansi);
    assert_eq!(
        find_span(
            &ansi_lines,
            &format!("[{ICON_BRANCH_FALLBACK}{NBSP}PR{NBSP}#1941]")
        )
        .expect("ansi16 badge")
        .style,
        Style::fg(Color::Blue),
    );
}

#[test]
fn split_pr_badges_reject_non_matching_contexts_and_match_streaming() {
    let dark = palette_for(Preset::Dark);
    for input in [
        "SUPR **#1941**",
        "**SU**PR **#1941**",
        "PR **#1941abc**",
        "PR `#1941:`",
        "PR `#1941abc`",
        "### PR **#1941**",
        "### PR `#1941`",
        "PR **#12345678**",
        "PR [#1941](https://example.com)",
        "`PR ` **#1941**",
        "```\nPR **#1941**\n```",
    ] {
        let rendered = render_with_palette(input, 120, &dark);
        assert!(
            find_span(&rendered, &format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#")).is_none(),
            "unexpected PR badge for {input:?}: {:?}",
            line_texts(&rendered)
        );
    }

    // Unpaletted render leaves split PR text unchanged.
    assert!(find_span(&render("Opened PR **#1941**", 120), ICON_PR_NERD).is_none());

    // Byte-by-byte streaming parity across bold, italic, and inline code splits.
    for md in [
        "Opened PR **#1941**: https://github.com/example/repo/pull/1941",
        "PR **#1941:** and PR *#1942* and PR `#1943`",
    ] {
        let mut cache = StreamingMarkdownCache::new();
        cache.set_palette(&dark);
        for end in 1..=md.len() {
            if md.is_char_boundary(end) {
                assert_eq!(
                    cache.render_append(&md[..end], 120),
                    render_with_palette(&md[..end], 120, &dark),
                    "split PR streaming parity {md:?} at {end}"
                );
            }
        }
    }
}

#[test]
fn file_icons_render_on_paletted_themes_and_skip_ansi16_and_plain() {
    let dark = palette_for(Preset::Dark);
    let light = palette_for(Preset::Light);
    let hc = palette_for(Preset::HighContrast);
    let ansi = palette_for(Preset::Ansi16);

    let md = concat!(
        "`src/lib.rs` `agent/kernel/foo.rs:306` `agent/kernel/foo.rs:341-405` ",
        "`agent/kernel/foo.rs#L123` `src/Cargo.toml` `src/app.ts` `src/View.tsx` ",
        "`app/run.py` `cmd/main.go` `web/pkg.json` `cfg/app.toml` `ci/build.yml` ",
        "`guides/intro.md` `bin/run.sh` `./Dockerfile` `proto/agent.proto` ",
        "`agent/kernel/`"
    );

    let expected_icons = [
        (
            "\u{e7a8}",
            "src/lib.rs",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        (
            "\u{e7a8}",
            "agent/kernel/foo.rs:306",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        (
            "\u{e7a8}",
            "agent/kernel/foo.rs:341-405",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        (
            "\u{e7a8}",
            "agent/kernel/foo.rs#L123",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        (
            "\u{e7a8}",
            "src/Cargo.toml",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        (
            "\u{e628}",
            "src/app.ts",
            Color::Rgb(0x60, 0xa5, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
        (
            "\u{e7ba}",
            "src/View.tsx",
            Color::Rgb(0x67, 0xe8, 0xf9),
            Color::Rgb(0x0e, 0x74, 0x90),
        ),
        (
            "\u{e73c}",
            "app/run.py",
            Color::Rgb(0x60, 0xa5, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
        (
            "\u{e627}",
            "cmd/main.go",
            Color::Rgb(0x5e, 0xea, 0xd4),
            Color::Rgb(0x0f, 0x76, 0x6e),
        ),
        (
            "\u{e60b}",
            "web/pkg.json",
            Color::Rgb(0xfb, 0xbf, 0x24),
            Color::Rgb(0x8a, 0x52, 0x00),
        ),
        (
            "\u{e6b2}",
            "cfg/app.toml",
            Color::Rgb(0xa6, 0xad, 0xc8),
            Color::Rgb(0x5c, 0x5f, 0x77),
        ),
        (
            "\u{e6a9}",
            "ci/build.yml",
            Color::Rgb(0xfb, 0x71, 0x85),
            Color::Rgb(0xbe, 0x12, 0x3c),
        ),
        (
            "\u{e73e}",
            "guides/intro.md",
            Color::Rgb(0x7d, 0xd3, 0xfc),
            Color::Rgb(0x03, 0x69, 0xa1),
        ),
        (
            "\u{f489}",
            "bin/run.sh",
            Color::Rgb(0x86, 0xef, 0xac),
            Color::Rgb(0x16, 0x65, 0x34),
        ),
        (
            "\u{f308}",
            "./Dockerfile",
            Color::Rgb(0x38, 0xbd, 0xf8),
            Color::Rgb(0x03, 0x69, 0xa1),
        ),
        (
            "\u{e6b2}",
            "proto/agent.proto",
            Color::Rgb(0xc4, 0xb5, 0xfd),
            Color::Rgb(0x6d, 0x28, 0xd9),
        ),
        (
            "\u{f413}",
            "agent/kernel/",
            Color::Rgb(0x89, 0xb4, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
    ];

    for (palette, is_light) in [(&dark, false), (&hc, false), (&light, true)] {
        let lines = render_with_palette(md, 400, palette);
        assert_eq!(lines.len(), 1);
        let spans = &lines[0].0;
        for (glyph, path, dark_fg, light_fg) in expected_icons {
            let pos = spans
                .iter()
                .position(|s| s.text == path)
                .unwrap_or_else(|| panic!("missing path span {path:?}"));
            assert!(pos > 0, "expected icon span before {path:?}");
            let icon_span = &spans[pos - 1];
            let path_span = &spans[pos];
            assert_eq!(icon_span.text, format!("{glyph}{NBSP}"), "{path:?}");
            assert!(
                !icon_span.style.underline,
                "icon for {path:?} must not be underlined"
            );
            assert_eq!(
                icon_span.style.fg,
                if is_light { light_fg } else { dark_fg },
                "{path:?}"
            );
            assert_eq!(
                path_span.style,
                Style::fg(palette.link_fg).underline(),
                "path style for {path:?} changed"
            );
        }
    }

    // Ansi16 and unpaletted render emit no file icons or RGB escapes.
    let ansi_lines = render_with_palette(md, 400, &ansi);
    for span in ansi_lines.iter().flat_map(|l| l.0.iter()) {
        assert!(
            !matches!(span.style.fg, Color::Rgb(..)),
            "RGB leaked on Ansi16: {span:?}"
        );
        assert!(!span.text.contains('\u{e7a8}') && !span.text.contains('\u{f413}'));
    }
    let plain_lines = render(md, 400);
    for (glyph, ..) in expected_icons {
        assert!(
            find_span(&plain_lines, glyph).is_none(),
            "plain render emitted {glyph:?}"
        );
    }
}

#[test]
fn file_icons_links_headings_wrap_and_streaming_parity() {
    let dark = palette_for(Preset::Dark);

    // file:// link and backticked file:// link emit exactly one icon; https:// emits none.
    let links_md = "[hosted.rs](file:///opt/app/hosted.rs) [`hosted.rs`](file:///opt/app/hosted.rs) [a.rs](https://example.com/a.rs) `https://example.com/a.rs`";
    let rendered = render_with_palette(links_md, 200, &dark);
    let text = line_texts(&rendered).join("\n");
    assert_eq!(
        text.matches(&format!("\u{e7a8}{NBSP}")).count(),
        2,
        "expected exactly 2 Rust icons (no double icon, none for https): {text:?}"
    );
    let spans = &rendered[0].0;
    let hosted_positions: Vec<_> = spans
        .iter()
        .enumerate()
        .filter(|(_, s)| s.text == "hosted.rs")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(hosted_positions.len(), 2);
    for pos in hosted_positions {
        assert_eq!(spans[pos - 1].text, format!("\u{e7a8}{NBSP}"));
        assert!(!spans[pos - 1].style.underline);
        assert!(spans[pos].style.underline);
    }

    // Heading color inheritance (uniform heading blue, non-underlined icon).
    let heading_md = "## Check `src/lib.rs` and [hosted.rs](file:///opt/app/hosted.rs)";
    let h_lines = render_with_palette(heading_md, 120, &dark);
    let h_spans = &h_lines[0].0;
    for path in ["src/lib.rs", "hosted.rs"] {
        let pos = h_spans
            .iter()
            .position(|s| s.text == path)
            .expect("heading path");
        assert!(
            h_spans[pos - 1].text.ends_with(&format!("\u{e7a8}{NBSP}")),
            "got {:?}",
            h_spans[pos - 1].text
        );
        assert_eq!(h_spans[pos - 1].style.fg, dark.heading_fg);
        assert!(!h_spans[pos - 1].style.underline);
        assert!(h_spans[pos - 1].style.bold);
        assert_eq!(h_spans[pos].style.fg, dark.heading_fg);
        assert!(h_spans[pos].style.underline);
    }

    // NBSP keeps the icon attached to the path across line wraps.
    let wrapped = render_with_palette("abcd `src/lib.rs`", 12, &dark);
    assert_eq!(
        wrapped.len(),
        2,
        "expected wrap: {:?}",
        line_texts(&wrapped)
    );
    assert_eq!(wrapped[0].text(), "abcd");
    assert_eq!(wrapped[1].text(), format!("\u{e7a8}{NBSP}src/lib.rs"));

    // Byte-by-byte streaming parity.
    for md in [
        "Open `src/lib.rs:42` and [`hosted.rs`](file:///opt/app/hosted.rs) or `agent/kernel/`",
        "## Heading `src/app.ts` and [main.go](file:///opt/app/main.go)",
        "Check `https://example.com/a.rs` vs `bin/run.sh`",
    ] {
        let mut cache = StreamingMarkdownCache::new();
        cache.set_palette(&dark);
        for end in 1..=md.len() {
            if md.is_char_boundary(end) {
                assert_eq!(
                    cache.render_append(&md[..end], 40),
                    render_with_palette(&md[..end], 40, &dark),
                    "file icon streaming parity {md:?} at {end}"
                );
            }
        }
    }
}

#[test]
fn github_link_icons_render_across_surfaces_themes_and_keep_pr_capsules_clean() {
    const GH: &str = "\u{e709}";
    let gh_prefix = format!("{GH}{NBSP}");
    let dark = palette_for(Preset::Dark);
    let light = palette_for(Preset::Light);
    let hc = palette_for(Preset::HighContrast);
    let ansi = palette_for(Preset::Ansi16);

    // 1. Bare URL, markdown link, backticked URL, and backticked markdown link (no double icon).
    let bare = "See https://github.com/toshicloud/agent/pull/2022 now";
    let bare_lines = render_with_palette(bare, 120, &dark);
    let bare_spans = &bare_lines[0].0;
    let url_pos = bare_spans
        .iter()
        .position(|s| s.text == "https://github.com/toshicloud/agent/pull/2022")
        .expect("bare GitHub URL span");
    assert_eq!(bare_spans[url_pos - 1].text, gh_prefix);
    assert_eq!(
        bare_spans[url_pos - 1].style.fg,
        Color::Rgb(0xcd, 0xd6, 0xf4)
    );
    assert!(!bare_spans[url_pos - 1].style.underline);
    assert!(bare_spans[url_pos].style.underline);
    assert_eq!(bare_spans[url_pos].style.fg, dark.link_fg);

    // Markdown link [repo](https://github.com/org/repo) gets one icon before label and none in suffix.
    let md_link = "Open [repo](https://github.com/org/repo)";
    let link_lines = render_with_palette(md_link, 120, &dark);
    let link_text = line_texts(&link_lines).join("\n");
    assert_eq!(link_text.matches(GH).count(), 1, "{link_text:?}");
    let l_spans = &link_lines[0].0;
    let repo_pos = l_spans
        .iter()
        .position(|s| s.text == "repo")
        .expect("repo span");
    assert_eq!(l_spans[repo_pos - 1].text, gh_prefix);
    assert!(!l_spans[repo_pos - 1].style.underline);
    assert!(l_spans[repo_pos].style.underline);

    // Backticked URL and backticked URL inside markdown link (never double icon).
    for (input, needle) in [
        (
            "Run `https://github.com/org/repo`",
            "https://github.com/org/repo",
        ),
        (
            "Open [`https://github.com/org/repo`](https://github.com/org/repo)",
            "https://github.com/org/repo",
        ),
    ] {
        let lines = render_with_palette(input, 120, &dark);
        let joined = line_texts(&lines).join("\n");
        assert_eq!(joined.matches(GH).count(), 1, "{input:?} -> {joined:?}");
        let spans = &lines[0].0;
        let pos = spans.iter().position(|s| s.text == needle).expect(input);
        assert_eq!(spans[pos - 1].text, gh_prefix, "{input:?}");
        assert!(!spans[pos - 1].style.underline, "{input:?}");
        assert!(spans[pos].style.underline, "{input:?}");
    }

    // Light and HighContrast palettes.
    let light_lines = render_with_palette(md_link, 120, &light);
    assert_eq!(
        find_span(&light_lines, GH).expect("light icon").style.fg,
        Color::Rgb(0x24, 0x29, 0x2f)
    );
    let hc_lines = render_with_palette(md_link, 120, &hc);
    assert_eq!(
        find_span(&hc_lines, GH).expect("hc icon").style.fg,
        Color::Rgb(0xcd, 0xd6, 0xf4)
    );

    // Ansi16 emits no GitHub glyph or RGB color; unpaletted render() emits no icon.
    let ansi_lines = render_with_palette(bare, 120, &ansi);
    assert!(!line_texts(&ansi_lines).join("\n").contains(GH));
    assert!(
        ansi_lines
            .iter()
            .flat_map(|l| &l.0)
            .all(|s| !matches!(s.style.fg, Color::Rgb(..)))
    );
    let plain_lines = render(md_link, 120);
    assert!(!line_texts(&plain_lines).join("\n").contains(GH));

    // Heading color inheritance: bold heading fg, non-underlined icon.
    let h_lines = render_with_palette("## See [repo](https://github.com/org/repo)", 120, &dark);
    let h_spans = &h_lines[0].0;
    let h_pos = h_spans
        .iter()
        .position(|s| s.text == "repo")
        .expect("heading repo");
    assert!(
        h_spans[h_pos - 1].text.ends_with(&gh_prefix),
        "{:?}",
        h_spans[h_pos - 1].text
    );
    assert_eq!(h_spans[h_pos - 1].style.fg, dark.heading_fg);
    assert!(h_spans[h_pos - 1].style.bold);
    assert!(!h_spans[h_pos - 1].style.underline);

    // PR capsule links stay untouched (no extra GitHub icon before capsule or in URL suffix).
    let pr_md = "Merged [PR #1927](https://github.com/toshicloud/agent/pull/1927)";
    let pr_lines = render_with_palette(pr_md, 120, &dark);
    let pr_text = line_texts(&pr_lines).join("\n");
    assert!(
        !pr_text.contains(GH),
        "PR capsule should not gain GitHub icon: {pr_text:?}"
    );
    assert!(
        pr_text.contains(&format!("{ICON_PR_NERD}{NBSP}PR{NBSP}#1927")),
        "{pr_text:?}"
    );

    // Non-GitHub URLs emit no GitHub icon on any surface.
    for other in [
        "See https://example.com/a.rs",
        "Open [ex](https://example.com/a.rs)",
        "Run `https://example.com/a.rs`",
    ] {
        let lines = render_with_palette(other, 120, &dark);
        assert!(!line_texts(&lines).join("\n").contains(GH), "{other:?}");
    }

    // NBSP keeps the GitHub icon attached across line wraps.
    let wrapped = render_with_palette("abcdef [repo](https://github.com/a/b)", 10, &dark);
    assert_eq!(wrapped[0].text(), "abcdef");
    assert!(
        wrapped[1].text().starts_with(&format!("{gh_prefix}repo")),
        "{:?}",
        line_texts(&wrapped)
    );

    // Byte-by-byte streaming parity.
    for md in [
        "See https://github.com/org/repo and [repo](https://github.com/org/repo)",
        "## See [repo](https://github.com/org/repo) and `https://github.com/org/repo`",
        "Merged [PR #1927](https://github.com/toshicloud/agent/pull/1927) vs [`https://github.com/a/b`](https://github.com/a/b)",
    ] {
        let mut cache = StreamingMarkdownCache::new();
        cache.set_palette(&dark);
        for end in 1..=md.len() {
            if md.is_char_boundary(end) {
                assert_eq!(
                    cache.render_append(&md[..end], 48),
                    render_with_palette(&md[..end], 48, &dark),
                    "github icon streaming parity {md:?} at {end}"
                );
            }
        }
    }
}
