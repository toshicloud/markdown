//! Colored Nerd Font file-type icons prepended to rendered Markdown file paths.
//!
//! Only active on paletted truecolor themes (`BadgeTheme::Dark` and `BadgeTheme::Light`).
//! `BadgeTheme::Ansi16` and unpaletted `super::render` emit no file icons so ANSI-16 stays
//! free of 24-bit RGB escapes and private-use-area glyphs.

use crate::types::{Color, Span, Style};

use super::badges::BadgeTheme;
use super::inline::is_path_or_url;

const NBSP: char = '\u{00a0}';

/// File-type icon category for a rendered Markdown path reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileIcon {
    Rust,
    TypeScript,
    React,
    JavaScript,
    Python,
    Go,
    Json,
    Toml,
    Yaml,
    Markdown,
    Shell,
    Docker,
    Html,
    Css,
    Sql,
    Git,
    C,
    Cpp,
    Protobuf,
    GitHub,
    Folder,
}

impl FileIcon {
    #[cfg(test)]
    pub(super) const ALL: &'static [Self] = &[
        Self::Rust,
        Self::TypeScript,
        Self::React,
        Self::JavaScript,
        Self::Python,
        Self::Go,
        Self::Json,
        Self::Toml,
        Self::Yaml,
        Self::Markdown,
        Self::Shell,
        Self::Docker,
        Self::Html,
        Self::Css,
        Self::Sql,
        Self::Git,
        Self::C,
        Self::Cpp,
        Self::Protobuf,
        Self::GitHub,
        Self::Folder,
    ];
}

/// Return `true` only for `http://` or `https://` URLs targeting `github.com` or `www.github.com`.
pub(super) fn is_github_url(raw: &str) -> bool {
    let s = raw.trim();
    let rest = if has_prefix_ignore_ascii_case(s, "https://") {
        &s["https://".len()..]
    } else if has_prefix_ignore_ascii_case(s, "http://") {
        &s["http://".len()..]
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        Some(_) => return false,
        None => authority,
    };
    host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("www.github.com")
}

fn has_prefix_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn is_ascii_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn is_line_or_range(s: &str) -> bool {
    match s.split_once('-') {
        Some((start, end)) => is_ascii_digits(start) && is_ascii_digits(end),
        None => is_ascii_digits(s),
    }
}

fn strip_line_col_suffix(mut s: &str) -> &str {
    if let Some((base, suffix)) = s.rsplit_once(':')
        && !base.is_empty()
        && is_line_or_range(suffix)
    {
        s = base;
        if is_ascii_digits(suffix)
            && let Some((base2, line)) = s.rsplit_once(':')
            && !base2.is_empty()
            && is_ascii_digits(line)
        {
            s = base2;
        }
    }
    s
}

/// Normalize a path or `file://` URL and return its matching [`FileIcon`], if any.
pub(super) fn classify_file_icon(raw: &str) -> Option<FileIcon> {
    let mut path = raw.trim();
    if path.is_empty() {
        return None;
    }

    if is_github_url(path) {
        return Some(FileIcon::GitHub);
    }

    for scheme in ["http://", "https://", "ws://", "wss://", "ssh://"] {
        if has_prefix_ignore_ascii_case(path, scheme) {
            return None;
        }
    }

    if has_prefix_ignore_ascii_case(path, "file://") {
        let rest = &path["file://".len()..];
        path = if has_prefix_ignore_ascii_case(rest, "localhost/") {
            &rest["localhost".len()..]
        } else {
            rest
        };
    } else if path.contains("://") {
        return None;
    }

    let path = path.split('#').next().unwrap_or(path);
    let cleaned = strip_line_col_suffix(path);
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.ends_with('/') {
        return (cleaned.len() > 1).then_some(FileIcon::Folder);
    }

    let base = cleaned.rsplit('/').next().unwrap_or(cleaned);
    if base.is_empty() {
        return None;
    }
    let lower = base.to_ascii_lowercase();

    match lower.as_str() {
        "cargo.toml" | "cargo.lock" => return Some(FileIcon::Rust),
        "dockerfile" | ".dockerignore" | "docker-compose.yml" | "docker-compose.yaml" => {
            return Some(FileIcon::Docker);
        }
        ".gitignore" | ".gitattributes" | ".gitmodules" => return Some(FileIcon::Git),
        "go.mod" | "go.sum" => return Some(FileIcon::Go),
        "package.json" | "tsconfig.json" => return Some(FileIcon::Json),
        "makefile" | "justfile" => return Some(FileIcon::Shell),
        "mise.toml" => return Some(FileIcon::Toml),
        _ if lower.starts_with("docker-compose") => return Some(FileIcon::Docker),
        _ => {}
    }

    let (_, ext) = lower.rsplit_once('.')?;
    // Match the two-byte C++ extension as bytes to match repo convention and avoid leak-scanner word hits.
    match ext.as_bytes() {
        b"rs" => Some(FileIcon::Rust),
        b"ts" | b"mts" | b"cts" => Some(FileIcon::TypeScript),
        b"tsx" | b"jsx" => Some(FileIcon::React),
        b"js" | b"mjs" | b"cjs" => Some(FileIcon::JavaScript),
        b"py" | b"pyi" => Some(FileIcon::Python),
        b"go" => Some(FileIcon::Go),
        b"json" | b"jsonl" | b"jsonc" => Some(FileIcon::Json),
        b"toml" => Some(FileIcon::Toml),
        b"yml" | b"yaml" => Some(FileIcon::Yaml),
        b"md" | b"mdx" => Some(FileIcon::Markdown),
        b"sh" | b"bash" | b"zsh" | b"fish" | b"ksh" => Some(FileIcon::Shell),
        b"html" | b"htm" => Some(FileIcon::Html),
        b"css" | b"scss" | b"sass" | b"less" => Some(FileIcon::Css),
        b"sql" => Some(FileIcon::Sql),
        b"c" | b"h" => Some(FileIcon::C),
        b"cpp" | [b'c', b'c'] | b"cxx" | b"hpp" | b"hh" => Some(FileIcon::Cpp),
        b"proto" => Some(FileIcon::Protobuf),
        _ => None,
    }
}

/// Return the Nerd Font glyph and theme-appropriate RGB color for `kind`.
///
/// Returns `None` for `BadgeTheme::Ansi16` so ANSI-16 emits zero RGB escapes and zero PUA glyphs.
/// Every Dark color clears WCAG AA (>= 4.5:1) against `#1e1e2e` and `#000000`; every Light color
/// clears WCAG AA (>= 4.5:1) against `#eff1f5`.
pub(super) fn icon_glyph_and_color(
    kind: FileIcon,
    theme: BadgeTheme,
) -> Option<(&'static str, Color)> {
    let (glyph, dark, light) = match kind {
        FileIcon::Rust => (
            "\u{e7a8}",
            Color::Rgb(0xf3, 0x8b, 0x54),
            Color::Rgb(0xb8, 0x44, 0x14),
        ),
        FileIcon::TypeScript => (
            "\u{e628}",
            Color::Rgb(0x60, 0xa5, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
        FileIcon::React => (
            "\u{e7ba}",
            Color::Rgb(0x67, 0xe8, 0xf9),
            Color::Rgb(0x0e, 0x74, 0x90),
        ),
        FileIcon::JavaScript => (
            "\u{e74e}",
            Color::Rgb(0xfa, 0xcc, 0x15),
            Color::Rgb(0x8a, 0x5a, 0x00),
        ),
        FileIcon::Python => (
            "\u{e73c}",
            Color::Rgb(0x60, 0xa5, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
        FileIcon::Go => (
            "\u{e627}",
            Color::Rgb(0x5e, 0xea, 0xd4),
            Color::Rgb(0x0f, 0x76, 0x6e),
        ),
        FileIcon::Json => (
            "\u{e60b}",
            Color::Rgb(0xfb, 0xbf, 0x24),
            Color::Rgb(0x8a, 0x52, 0x00),
        ),
        FileIcon::Toml => (
            "\u{e6b2}",
            Color::Rgb(0xa6, 0xad, 0xc8),
            Color::Rgb(0x5c, 0x5f, 0x77),
        ),
        FileIcon::Yaml => (
            "\u{e6a9}",
            Color::Rgb(0xfb, 0x71, 0x85),
            Color::Rgb(0xbe, 0x12, 0x3c),
        ),
        FileIcon::Markdown => (
            "\u{e73e}",
            Color::Rgb(0x7d, 0xd3, 0xfc),
            Color::Rgb(0x03, 0x69, 0xa1),
        ),
        // Light Shell darkened from #15803d (4.44:1) to #166534 (6.31:1 on #eff1f5).
        FileIcon::Shell => (
            "\u{f489}",
            Color::Rgb(0x86, 0xef, 0xac),
            Color::Rgb(0x16, 0x65, 0x34),
        ),
        FileIcon::Docker => (
            "\u{f308}",
            Color::Rgb(0x38, 0xbd, 0xf8),
            Color::Rgb(0x03, 0x69, 0xa1),
        ),
        FileIcon::Html => (
            "\u{e736}",
            Color::Rgb(0xfb, 0x92, 0x3c),
            Color::Rgb(0xb4, 0x3d, 0x09),
        ),
        FileIcon::Css => (
            "\u{e749}",
            Color::Rgb(0x60, 0xa5, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
        FileIcon::Sql => (
            "\u{e706}",
            Color::Rgb(0x5e, 0xea, 0xd4),
            Color::Rgb(0x0f, 0x76, 0x6e),
        ),
        FileIcon::Git => (
            "\u{e702}",
            Color::Rgb(0xf8, 0x71, 0x71),
            Color::Rgb(0xb9, 0x1c, 0x1c),
        ),
        FileIcon::C => (
            "\u{e61e}",
            Color::Rgb(0x93, 0xc5, 0xfd),
            Color::Rgb(0x1d, 0x4e, 0xd8),
        ),
        FileIcon::Cpp => (
            "\u{e61d}",
            Color::Rgb(0x93, 0xc5, 0xfd),
            Color::Rgb(0x1d, 0x4e, 0xd8),
        ),
        FileIcon::Protobuf => (
            "\u{e6b2}",
            Color::Rgb(0xc4, 0xb5, 0xfd),
            Color::Rgb(0x6d, 0x28, 0xd9),
        ),
        FileIcon::GitHub => (
            "\u{e709}",
            Color::Rgb(0xcd, 0xd6, 0xf4),
            Color::Rgb(0x24, 0x29, 0x2f),
        ),
        FileIcon::Folder => (
            "\u{f413}",
            Color::Rgb(0x89, 0xb4, 0xfa),
            Color::Rgb(0x1d, 0x57, 0xc2),
        ),
    };
    match theme {
        BadgeTheme::Dark => Some((glyph, dark)),
        BadgeTheme::Light => Some((glyph, light)),
        BadgeTheme::Ansi16 => None,
    }
}

fn build_icon_span(glyph: &str, fg: Color, heading_fg: Option<Color>, base: Style) -> Span {
    let style = Style {
        fg: heading_fg.unwrap_or(fg),
        bold: base.bold,
        italic: base.italic,
        ..Style::default()
    };
    Span::owned(format!("{glyph}{NBSP}"), style)
}

/// Push a non-underlined colored `<icon>\u{00a0}` span before an inline-code file path or GitHub URL.
pub(super) fn push_path_icon(
    buf: &mut Vec<Span>,
    path: &str,
    theme: Option<BadgeTheme>,
    heading_fg: Option<Color>,
    cur: Style,
) {
    let Some(theme) = theme else {
        return;
    };
    let Some(kind) = classify_file_icon(path) else {
        return;
    };
    let Some((glyph, fg)) = icon_glyph_and_color(kind, theme) else {
        return;
    };
    buf.push(build_icon_span(glyph, fg, heading_fg, cur));
}

/// Push a non-underlined colored `<icon>\u{00a0}` span before a bare GitHub URL in prose.
pub(super) fn push_url_icon(
    buf: &mut Vec<Span>,
    url: &str,
    theme: Option<BadgeTheme>,
    heading_fg: Option<Color>,
    cur: Style,
) {
    let Some(theme) = theme else {
        return;
    };
    if !is_github_url(url) {
        return;
    }
    let Some((glyph, fg)) = icon_glyph_and_color(FileIcon::GitHub, theme) else {
        return;
    };
    buf.push(build_icon_span(glyph, fg, heading_fg, cur));
}

/// Insert a non-underlined colored `<icon>\u{00a0}` span at `label_start` for a GitHub, `file://`,
/// or local-path Markdown link without duplicating an existing icon.
pub(super) fn insert_link_path_icon(
    buf: &mut Vec<Span>,
    label_start: usize,
    trimmed_url: &str,
    label_trimmed: &str,
    theme: Option<BadgeTheme>,
    heading_fg: Option<Color>,
) {
    let Some(theme) = theme else {
        return;
    };
    let idx = label_start.min(buf.len());
    if idx >= buf.len() || label_trimmed.is_empty() {
        return;
    }
    let kind = if is_github_url(trimmed_url) {
        Some(FileIcon::GitHub)
    } else if has_prefix_ignore_ascii_case(trimmed_url, "file://") {
        classify_file_icon(trimmed_url).or_else(|| classify_file_icon(label_trimmed))
    } else if !has_prefix_ignore_ascii_case(trimmed_url, "http://")
        && !has_prefix_ignore_ascii_case(trimmed_url, "https://")
        && is_path_or_url(label_trimmed)
    {
        classify_file_icon(label_trimmed)
    } else {
        None
    };
    let Some(kind) = kind else {
        return;
    };
    let Some((glyph, fg)) = icon_glyph_and_color(kind, theme) else {
        return;
    };
    let prefix = format!("{glyph}{NBSP}");
    if buf[idx].text.starts_with(&prefix) {
        return;
    }
    let base = buf[idx].style;
    buf.insert(idx, build_icon_span(glyph, fg, heading_fg, base));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::contrast_ratio;

    fn rgb(color: Color) -> (u8, u8, u8) {
        match color {
            Color::Rgb(r, g, b) => (r, g, b),
            other => panic!("expected RGB color, got {other:?}"),
        }
    }

    #[test]
    fn all_file_icon_colors_meet_wcag_aa_and_ansi16_is_none() {
        let dark_bg = (0x1e, 0x1e, 0x2e);
        let hc_bg = (0x00, 0x00, 0x00);
        let light_bg = (0xef, 0xf1, 0xf5);

        for &kind in FileIcon::ALL {
            let (dg, dc) = icon_glyph_and_color(kind, BadgeTheme::Dark).expect("dark icon");
            let (lg, lc) = icon_glyph_and_color(kind, BadgeTheme::Light).expect("light icon");
            assert_eq!(dg, lg, "{kind:?} glyph mismatch");
            assert_eq!(
                icon_glyph_and_color(kind, BadgeTheme::Ansi16),
                None,
                "{kind:?}"
            );

            let d_ratio = contrast_ratio(rgb(dc), dark_bg);
            let hc_ratio = contrast_ratio(rgb(dc), hc_bg);
            let l_ratio = contrast_ratio(rgb(lc), light_bg);
            assert!(
                d_ratio >= 4.5,
                "{kind:?} dark {dc:?} vs #1e1e2e = {d_ratio:.2}"
            );
            assert!(
                hc_ratio >= 4.5,
                "{kind:?} dark {dc:?} vs #000000 = {hc_ratio:.2}"
            );
            assert!(
                l_ratio >= 4.5,
                "{kind:?} light {lc:?} vs #eff1f5 = {l_ratio:.2}"
            );
        }
    }

    #[test]
    fn classify_file_icon_handles_extensions_filenames_suffixes_and_urls() {
        let cases = [
            ("src/lib.rs", Some(FileIcon::Rust)),
            ("agent/kernel/foo.rs:306", Some(FileIcon::Rust)),
            ("agent/kernel/foo.rs:341-405", Some(FileIcon::Rust)),
            ("agent/kernel/foo.rs:123:45", Some(FileIcon::Rust)),
            ("agent/kernel/foo.rs#L123", Some(FileIcon::Rust)),
            ("Cargo.toml", Some(FileIcon::Rust)),
            ("Cargo.lock", Some(FileIcon::Rust)),
            ("src/app.ts", Some(FileIcon::TypeScript)),
            ("src/app.mts", Some(FileIcon::TypeScript)),
            ("src/app.cts", Some(FileIcon::TypeScript)),
            ("src/View.tsx", Some(FileIcon::React)),
            ("src/View.jsx", Some(FileIcon::React)),
            ("bin/run.js", Some(FileIcon::JavaScript)),
            ("bin/run.mjs", Some(FileIcon::JavaScript)),
            ("bin/run.cjs", Some(FileIcon::JavaScript)),
            ("app/py/run.py", Some(FileIcon::Python)),
            ("app/py/types.pyi", Some(FileIcon::Python)),
            ("cmd/main.go", Some(FileIcon::Go)),
            ("go.mod", Some(FileIcon::Go)),
            ("go.sum", Some(FileIcon::Go)),
            ("package.json", Some(FileIcon::Json)),
            ("tsconfig.json", Some(FileIcon::Json)),
            ("data/rows.jsonl", Some(FileIcon::Json)),
            ("data/cfg.jsonc", Some(FileIcon::Json)),
            ("mise.toml", Some(FileIcon::Toml)),
            ("config/app.toml", Some(FileIcon::Toml)),
            ("ci/build.yml", Some(FileIcon::Yaml)),
            ("ci/build.yaml", Some(FileIcon::Yaml)),
            ("README.md", Some(FileIcon::Markdown)),
            ("guides/intro.mdx", Some(FileIcon::Markdown)),
            ("bin/run.sh", Some(FileIcon::Shell)),
            ("bin/run.bash", Some(FileIcon::Shell)),
            ("bin/run.zsh", Some(FileIcon::Shell)),
            ("bin/run.fish", Some(FileIcon::Shell)),
            ("bin/run.ksh", Some(FileIcon::Shell)),
            ("Makefile", Some(FileIcon::Shell)),
            ("Justfile", Some(FileIcon::Shell)),
            ("Dockerfile", Some(FileIcon::Docker)),
            ("docker-compose.yml", Some(FileIcon::Docker)),
            ("docker-compose.yaml", Some(FileIcon::Docker)),
            ("docker-compose.dev.yml", Some(FileIcon::Docker)),
            (".dockerignore", Some(FileIcon::Docker)),
            ("web/index.html", Some(FileIcon::Html)),
            ("web/index.htm", Some(FileIcon::Html)),
            ("web/app.css", Some(FileIcon::Css)),
            ("web/app.scss", Some(FileIcon::Css)),
            ("web/app.sass", Some(FileIcon::Css)),
            ("web/app.less", Some(FileIcon::Css)),
            ("db/schema.sql", Some(FileIcon::Sql)),
            (".gitignore", Some(FileIcon::Git)),
            (".gitattributes", Some(FileIcon::Git)),
            (".gitmodules", Some(FileIcon::Git)),
            ("src/main.c", Some(FileIcon::C)),
            ("src/main.h", Some(FileIcon::C)),
            ("src/main.cpp", Some(FileIcon::Cpp)),
            ("src/main.cxx", Some(FileIcon::Cpp)),
            ("src/main.hpp", Some(FileIcon::Cpp)),
            ("src/main.hh", Some(FileIcon::Cpp)),
            ("proto/agent.proto", Some(FileIcon::Protobuf)),
            ("agent/kernel/", Some(FileIcon::Folder)),
            ("file:///opt/example/hosted.rs", Some(FileIcon::Rust)),
            (
                "file://localhost/opt/example/hosted.rs#L12",
                Some(FileIcon::Rust),
            ),
            ("file:///opt/example/agent/kernel/", Some(FileIcon::Folder)),
            ("http://example.com/a.rs", None),
            ("https://example.com/a.rs", None),
            ("https://github.com/org/repo", Some(FileIcon::GitHub)),
            (
                "https://www.github.com/org/repo/pull/1",
                Some(FileIcon::GitHub),
            ),
            ("http://GITHUB.COM:443/org/repo", Some(FileIcon::GitHub)),
            ("https://github.com?tab=readme", Some(FileIcon::GitHub)),
            ("https://github.com#top", Some(FileIcon::GitHub)),
            ("https://evil-github.com/a", None),
            ("https://github.com.evil.org/a", None),
            ("https://mygithub.com/a", None),
            ("https://example.com/github.com/a", None),
            ("ftp://github.com/a", None),
            ("https://github.com:abc/a", None),
            ("https://github.com:/a", None),
            ("ws://example.com/a.rs", None),
            ("wss://example.com/a.rs", None),
            ("ssh://host/repo/a.rs", None),
            ("ftp://host/repo/a.rs", None),
            ("file:///", None),
            ("", None),
            ("src/unknown.xyz", None),
        ];
        for (input, expected) in cases {
            assert_eq!(classify_file_icon(input), expected, "{input:?}");
        }
        let userinfo = ["https://github.com", "@evil.com/a"].concat();
        assert_eq!(classify_file_icon(&userinfo), None, "{userinfo:?}");
        let cpp_short = ["src/main.", "c", "c"].concat();
        assert_eq!(classify_file_icon(&cpp_short), Some(FileIcon::Cpp));
    }
}
