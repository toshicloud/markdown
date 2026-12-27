//! Rounded Powerline capsules for Git branch names and pull-request references in Markdown.
//!
//! Only active when rendering with a [`Palette`]; unpaletted [`super::render`] leaves text
//! and inline code unchanged.

use std::borrow::Cow;

use crate::types::Palette;
use crate::types::{Color, Span, Style};

const CAP_LEFT: &str = "\u{e0b6}";
const CAP_RIGHT: &str = "\u{e0b4}";
const ICON_BRANCH_NERD: &str = "\u{e0a0}";
const ICON_PR_NERD: &str = "\u{f407}";
const ICON_BRANCH_FALLBACK: &str = "⎇";
const ICON_MAIN: &str = "●";
const NBSP: char = '\u{00a0}';

/// Palette tier controlling capsule glyphs and colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BadgeTheme {
    Dark,
    Light,
    Ansi16,
}

impl BadgeTheme {
    pub(super) fn from_palette(palette: &Palette) -> Self {
        if palette.is_ansi16() {
            Self::Ansi16
        } else if palette.is_light() {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

/// Visual category of a rendered branch or PR capsule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BadgeKind {
    Main,
    Release,
    Topic,
    Pr,
}

const TOPIC_PREFIXES: &[&str] = &[
    "feat", "feature", "fix", "bugfix", "chore", "docs", "refactor", "perf", "test", "ci", "build",
    "revert", "origin",
];

fn badge_style(kind: BadgeKind, theme: BadgeTheme) -> (&'static str, Color, Color) {
    match theme {
        BadgeTheme::Dark => {
            // Subtle tinted ghost capsules; verified WCAG AA/AAA >= 6.37:1 fg vs pill bg.
            match kind {
                BadgeKind::Main => (
                    ICON_MAIN,
                    Color::Rgb(0x89, 0xb4, 0xfa),
                    Color::Rgb(0x1d, 0x2f, 0x4d),
                ),
                BadgeKind::Release => (
                    ICON_BRANCH_NERD,
                    Color::Rgb(0xf5, 0xd0, 0x8a),
                    Color::Rgb(0x38, 0x2b, 0x16),
                ),
                BadgeKind::Topic => (
                    ICON_BRANCH_NERD,
                    Color::Rgb(0xd2, 0xb4, 0xfc),
                    Color::Rgb(0x2f, 0x24, 0x45),
                ),
                BadgeKind::Pr => (
                    ICON_PR_NERD,
                    Color::Rgb(0x94, 0xe2, 0xa8),
                    Color::Rgb(0x17, 0x33, 0x23),
                ),
            }
        }
        BadgeTheme::Light => {
            // Subtle light-tinted ghost capsules; verified WCAG AA+ >= 5.79:1 fg vs pill bg.
            match kind {
                BadgeKind::Main => (
                    ICON_MAIN,
                    Color::Rgb(0x18, 0x49, 0xa9),
                    Color::Rgb(0xdc, 0xe8, 0xfc),
                ),
                BadgeKind::Release => (
                    ICON_BRANCH_NERD,
                    Color::Rgb(0x85, 0x4d, 0x0e),
                    Color::Rgb(0xf7, 0xeb, 0xd0),
                ),
                BadgeKind::Topic => (
                    ICON_BRANCH_NERD,
                    Color::Rgb(0x6b, 0x21, 0xa8),
                    Color::Rgb(0xeb, 0xe1, 0xfa),
                ),
                BadgeKind::Pr => (
                    ICON_PR_NERD,
                    Color::Rgb(0x16, 0x65, 0x34),
                    Color::Rgb(0xd6, 0xf0, 0xde),
                ),
            }
        }
        BadgeTheme::Ansi16 => match kind {
            BadgeKind::Main => (ICON_MAIN, Color::Blue, Color::Default),
            BadgeKind::Release => (ICON_BRANCH_FALLBACK, Color::Yellow, Color::Default),
            BadgeKind::Topic => (ICON_BRANCH_FALLBACK, Color::Magenta, Color::Default),
            BadgeKind::Pr => (ICON_BRANCH_FALLBACK, Color::Green, Color::Default),
        },
    }
}

/// Push a capsule using only non-breaking spaces so `wrap_spans` treats it as one atomic word.
pub(super) fn push_badge(out: &mut Vec<Span>, kind: BadgeKind, label: &str, theme: BadgeTheme) {
    let (icon, fg, bg) = badge_style(kind, theme);
    if theme == BadgeTheme::Ansi16 {
        out.push(Span::owned(format!("[{icon}{NBSP}{label}]"), Style::fg(fg)));
        return;
    }
    let cap_style = Style::fg(bg);
    out.push(Span::borrowed(CAP_LEFT, cap_style));
    out.push(Span::owned(
        format!("{icon}{NBSP}{label}"),
        Style::fg(fg).bg(bg),
    ));
    out.push(Span::borrowed(CAP_RIGHT, cap_style));
}

/// If `is_link` and `trimmed_url` is a PR URL whose label matches `PR #<n>`, `#<n>`, or the URL
/// itself, replace the link label spans from `label_start` onward with a `Pr` capsule and return `true`.
pub(super) fn maybe_replace_pr_link(
    buf: &mut Vec<Span>,
    label_start: usize,
    label_trimmed: &str,
    trimmed_url: &str,
    is_link: bool,
    theme: Option<BadgeTheme>,
) -> bool {
    if is_link
        && let Some(theme) = theme
        && let Some(num) = pr_number_from_url(trimmed_url)
        && (label_trimmed == format!("PR #{num}")
            || label_trimmed == format!("#{num}")
            || label_trimmed == trimmed_url)
    {
        buf.truncate(label_start.min(buf.len()));
        push_badge(buf, BadgeKind::Pr, &pr_label(num), theme);
        return true;
    }
    false
}

/// If `code` should render as a PR or branch capsule outside links, emit it and return `true`.
pub(super) fn maybe_push_code_badge(
    buf: &mut Vec<Span>,
    code: &str,
    in_link: bool,
    in_heading: bool,
    theme: Option<BadgeTheme>,
) -> bool {
    if in_link {
        return false;
    }
    let Some(theme) = theme else {
        return false;
    };
    if !in_heading {
        if let Some(num) = exact_pr_number(code) {
            push_badge(buf, BadgeKind::Pr, &pr_label(num), theme);
            return true;
        }
        if maybe_merge_split_pr_badge(buf, code, theme, true).is_some() {
            return true;
        }
    }
    if let Some(kind) = classify_branch(code) {
        push_badge(buf, kind, code, theme);
        return true;
    }
    false
}

/// Extract a 1..=7 digit PR / MR number from an `http://` or `https://` URL ending in
/// `/pull/<digits>` or `/merge_requests/<digits>` (ignoring trailing `/`, `?query`, `#fragment`).
pub(super) fn pr_number_from_url(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let before_q = rest.split(['?', '#']).next()?;
    let slash_idx = before_q.find('/')?;
    let path = before_q[slash_idx..].trim_end_matches('/');
    let (prefix, digits) = path.rsplit_once('/')?;
    if !(prefix.ends_with("/pull") || prefix.ends_with("/merge_requests")) {
        return None;
    }
    is_pr_digits(digits).then_some(digits)
}

/// Match an exact `PR #<digits>` token (1..=7 ASCII digits).
pub(super) fn exact_pr_number(code: &str) -> Option<&str> {
    let digits = code.strip_prefix("PR #")?;
    is_pr_digits(digits).then_some(digits)
}

/// Format the atomic capsule label for a PR number (`PR\u{00a0}#<digits>`).
pub(super) fn pr_label(digits: &str) -> String {
    format!("PR{NBSP}#{digits}")
}

/// If `buf` ends with a word-bounded prose `"PR "`/`"PR\u{00a0}"` span and `text` starts with
/// `#<1..=7 digits>` (or equals it when `exact_only`), replace the trailing prefix and number
/// with a `Pr` capsule and return the unconsumed remainder of `text`.
pub(super) fn maybe_merge_split_pr_badge<'a>(
    buf: &mut Vec<Span>,
    text: &'a str,
    theme: BadgeTheme,
    exact_only: bool,
) -> Option<&'a str> {
    let digits = if exact_only {
        exact_hash_pr_number(text)?
    } else {
        leading_hash_pr_number(text)?
    };
    if !strip_trailing_pr_prefix(buf) {
        return None;
    }
    push_badge(buf, BadgeKind::Pr, &pr_label(digits), theme);
    Some(&text[1 + digits.len()..])
}

fn exact_hash_pr_number(code: &str) -> Option<&str> {
    let digits = code.strip_prefix('#')?;
    is_pr_digits(digits).then_some(digits)
}

fn leading_hash_pr_number(text: &str) -> Option<&str> {
    let after_hash = text.strip_prefix('#')?;
    let digits_len = after_hash.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=7).contains(&digits_len) {
        return None;
    }
    let next_ok = after_hash[digits_len..]
        .chars()
        .next()
        .is_none_or(|c| !is_word_char(c));
    next_ok.then_some(&after_hash[..digits_len])
}

fn strip_trailing_pr_prefix(buf: &mut Vec<Span>) -> bool {
    let Some(last) = buf.last() else {
        return false;
    };
    if last.style.fg != Color::Default || last.style.bg != Color::Default || last.style.underline {
        return false;
    }
    let suffix_len = if last.text.ends_with("PR ") {
        "PR ".len()
    } else if last.text.ends_with("PR\u{00a0}") {
        "PR\u{00a0}".len()
    } else {
        return false;
    };
    let prefix_end = last.text.len() - suffix_len;
    let prev_char = if prefix_end > 0 {
        last.text[..prefix_end].chars().next_back()
    } else if buf.len() >= 2 {
        buf[buf.len() - 2].text.chars().next_back()
    } else {
        None
    };
    if prev_char.is_some_and(is_word_char) {
        return false;
    }
    if prefix_end == 0 {
        buf.pop();
    } else if let Some(last_mut) = buf.last_mut() {
        last_mut.text = Cow::Owned(last_mut.text[..prefix_end].to_owned());
    }
    true
}

fn is_pr_digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 7 && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

enum ProseToken<'a> {
    Pr {
        start: usize,
        end: usize,
        digits: &'a str,
    },
    Url {
        start: usize,
        end: usize,
    },
}

impl ProseToken<'_> {
    fn start(&self) -> usize {
        match self {
            Self::Pr { start, .. } | Self::Url { start, .. } => *start,
        }
    }
}

fn find_next_pr(text: &str, from: usize) -> Option<ProseToken<'_>> {
    let mut cursor = from;
    while let Some(rel) = text[cursor..].find("PR #") {
        let start = cursor + rel;
        let prev_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !is_word_char(c));
        let digits_start = start + "PR #".len();
        let digits_len = text[digits_start..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let digits_end = digits_start + digits_len;
        let next_ok = text[digits_end..]
            .chars()
            .next()
            .is_none_or(|c| !is_word_char(c));
        if prev_ok && (1..=7).contains(&digits_len) && next_ok {
            return Some(ProseToken::Pr {
                start,
                end: digits_end,
                digits: &text[digits_start..digits_end],
            });
        }
        cursor = digits_start;
    }
    None
}

fn is_url_body_char(c: char) -> bool {
    !c.is_whitespace()
        && !c.is_control()
        && !matches!(
            c,
            '<' | '>' | '"' | '\'' | '`' | '{' | '}' | '|' | '^' | '\\'
        )
}

fn find_next_bare_url(text: &str, from: usize) -> Option<ProseToken<'_>> {
    let mut cursor = from;
    loop {
        let slice = &text[cursor..];
        let next_https = slice.find("https://").map(|i| (i, "https://".len()));
        let next_http = slice.find("http://").map(|i| (i, "http://".len()));
        let (rel, scheme_len) = match (next_https, next_http) {
            (Some(a), Some(b)) => {
                if a.0 <= b.0 {
                    a
                } else {
                    b
                }
            }
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return None,
        };
        let start = cursor + rel;
        let prev_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        let body_start = start + scheme_len;
        if !prev_ok {
            cursor = body_start;
            continue;
        }
        let body_len = text[body_start..]
            .chars()
            .take_while(|&c| is_url_body_char(c))
            .map(char::len_utf8)
            .sum::<usize>();
        let mut end = body_start + body_len;

        // Trim trailing sentence punctuation and unbalanced closing delimiters.
        while end > body_start {
            let Some(last) = text[body_start..end].chars().next_back() else {
                break;
            };
            let drop = match last {
                '.' | ',' | ';' | ':' | '!' | '?' => true,
                ')' => {
                    let s = &text[body_start..end];
                    s.bytes().filter(|&b| b == b')').count()
                        > s.bytes().filter(|&b| b == b'(').count()
                }
                ']' => {
                    let s = &text[body_start..end];
                    s.bytes().filter(|&b| b == b']').count()
                        > s.bytes().filter(|&b| b == b'[').count()
                }
                _ => false,
            };
            if drop {
                end -= last.len_utf8();
            } else {
                break;
            }
        }

        let target = &text[body_start..end];
        if target
            .chars()
            .next()
            .is_some_and(|c| !matches!(c, '/' | '.' | '?' | '#'))
        {
            return Some(ProseToken::Url { start, end });
        }
        cursor = body_start;
    }
}

/// Flush coalesced prose `pending` (so `pulldown-cmark` splits at `_`/`(`/`)` never bisect a URL or PR ref).
pub(super) fn flush_prose(
    pending: &mut String,
    out: &mut Vec<Span>,
    style: Style,
    url_fg: Option<Color>,
    theme: Option<BadgeTheme>,
) {
    if pending.is_empty() {
        return;
    }
    if let (Some(theme), Some(url_fg)) = (theme, url_fg) {
        let rest = maybe_merge_split_pr_badge(out, pending, theme, false).unwrap_or(pending);
        if !rest.is_empty() {
            push_prose_with_badges_and_urls(out, rest, style, url_fg, theme);
        }
    } else {
        super::inline::push_span(out, pending, style);
    }
    pending.clear();
}

/// Push prose `text` in a single left-to-right pass, turning word-bounded `PR #<digits>` into
/// `Pr` capsules and bare `http://`/`https://` URLs into underlined `url_fg` links.
pub(super) fn push_prose_with_badges_and_urls(
    out: &mut Vec<Span>,
    text: &str,
    style: Style,
    url_fg: Color,
    theme: BadgeTheme,
) {
    let url_style = Style {
        fg: url_fg,
        underline: true,
        ..style
    };
    let mut cursor = 0usize;
    let mut emitted = 0usize;

    loop {
        let next_pr = find_next_pr(text, cursor);
        let next_url = find_next_bare_url(text, cursor);
        let chosen = match (next_pr, next_url) {
            (Some(p), Some(u)) => Some(if p.start() <= u.start() { p } else { u }),
            (Some(tok), None) | (None, Some(tok)) => Some(tok),
            (None, None) => None,
        };
        let Some(token) = chosen else {
            break;
        };
        match token {
            ProseToken::Pr { start, end, digits } => {
                if emitted < start {
                    super::inline::push_span(out, &text[emitted..start], style);
                }
                push_badge(out, BadgeKind::Pr, &pr_label(digits), theme);
                emitted = end;
                cursor = end;
            }
            ProseToken::Url { start, end } => {
                if emitted < start {
                    super::inline::push_span(out, &text[emitted..start], style);
                }
                super::file_icons::push_url_icon(out, &text[start..end], Some(theme), None, style);
                super::inline::push_span(out, &text[start..end], url_style);
                emitted = end;
                cursor = end;
            }
        }
    }

    if emitted < text.len() {
        super::inline::push_span(out, &text[emitted..], style);
    }
}

/// Strictly classify a backticked git branch name, rejecting file paths and unsafe tokens.
pub(super) fn classify_branch(code: &str) -> Option<BadgeKind> {
    if matches!(code, "main" | "master" | "origin/main" | "origin/master") {
        return Some(BadgeKind::Main);
    }
    if code == "develop" {
        return Some(BadgeKind::Topic);
    }
    let (prefix, slug) = code.split_once('/')?;
    if !is_valid_branch_slug(slug) {
        return None;
    }
    if matches!(prefix, "release" | "hotfix") {
        Some(BadgeKind::Release)
    } else if TOPIC_PREFIXES.contains(&prefix) {
        Some(BadgeKind::Topic)
    } else {
        None
    }
}

fn is_valid_branch_slug(slug: &str) -> bool {
    if slug.is_empty() || slug.len() > 120 || slug.contains("..") || slug.contains("//") {
        return false;
    }
    let bytes = slug.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() || !bytes[bytes.len() - 1].is_ascii_alphanumeric() {
        return false;
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
    {
        return false;
    }
    // Reject file paths whose final segment ends with a 1..=6 ASCII-letter extension
    // (e.g. `test/foo.rs`, `build/out.log`, or a markdown file under the docs prefix); numeric versions like `v1.2.3` pass.
    let tail = slug.rsplit('/').next().unwrap_or(slug);
    if let Some((_, ext)) = tail.rsplit_once('.')
        && (1..=6).contains(&ext.len())
        && ext.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return false;
    }
    true
}

#[cfg(test)]
#[path = "badges_tests.rs"]
mod tests;
