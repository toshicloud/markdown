use crate::extract_code_blocks;

/// The language and code of each block, after checking that the indexes count up from zero.
fn blocks(markdown: &str) -> Vec<(String, String)> {
    let blocks = extract_code_blocks(markdown);
    assert!(blocks.iter().enumerate().all(|(i, b)| b.index == i));
    blocks.into_iter().map(|b| (b.language, b.code)).collect()
}

fn pair(language: &str, code: &str) -> (String, String) {
    (language.to_owned(), code.to_owned())
}

#[test]
fn reads_backtick_and_tilde_fences_in_order() {
    let text = "Here is Rust:\n\n```rust,no_run\nfn main() {\n    println!(\"hi\");\n}\n```\n\nAnd JSON:\n\n~~~json\n{\"ok\": true}\n~~~\n";
    assert_eq!(
        blocks(text),
        [
            pair("rust", "fn main() {\n    println!(\"hi\");\n}"),
            pair("json", "{\"ok\": true}"),
        ]
    );
}

#[test]
fn language_is_the_first_word_of_the_info_string() {
    for (info, language) in [
        ("", ""),
        ("   ", ""),
        ("  ts  ", "ts"),
        ("ts title=\"a.ts\"", "ts"),
        ("rust,ignore", "rust"),
        (",ignore", ""),
        ("C++", "C++"),
        ("a\\*b", "a*b"),
    ] {
        let text = format!("```{info}\nx\n```");
        assert_eq!(blocks(&text), [pair(language, "x")], "{info:?}");
    }
}

#[test]
fn drops_only_the_line_break_before_the_closing_fence() {
    assert_eq!(blocks("```\n\n a \n\n\n```"), [pair("", "\n a \n\n")]);
    assert_eq!(blocks("```\r\na\r\nb\r\n```\r\n"), [pair("", "a\nb")]);
}

#[test]
fn keeps_empty_blocks() {
    assert_eq!(blocks("```\n```"), [pair("", "")]);
    assert_eq!(blocks("```sh\n\n```"), [pair("sh", "")]);
    assert_eq!(blocks("```sh"), [pair("sh", "")]);
}

#[test]
fn a_longer_or_other_fence_holds_a_shorter_one() {
    assert_eq!(
        blocks("````md\n```rs\ninner\n```\n````\n\n~~~\n```\n~~~"),
        [pair("md", "```rs\ninner\n```"), pair("", "```")]
    );
}

#[test]
fn an_unclosed_fence_runs_to_the_end_of_its_container() {
    assert_eq!(blocks("```rs\nlet a = 1;"), [pair("rs", "let a = 1;")]);
    assert_eq!(
        blocks("> ```rs\n> quoted\n\n```py\nafter\n```"),
        [pair("rs", "quoted"), pair("py", "after")]
    );
}

#[test]
fn reads_fences_inside_lists_and_quotes_without_their_prefix() {
    assert_eq!(
        blocks("- item\n\n  ```rs\n  a\n    b\n  ```\n\n> ~~~py\n> c\n> ~~~"),
        [pair("rs", "a\n  b"), pair("py", "c")]
    );
}

#[test]
fn leaves_out_indented_code_and_inline_code() {
    assert_eq!(blocks(""), []);
    assert_eq!(blocks("Some `inline` and ```more``` code."), []);
    assert_eq!(
        blocks("    indented\n\ntext\n\n```\nfenced `x`\n```\n\n    again"),
        [pair("", "fenced `x`")]
    );
}

#[test]
fn keeps_markup_entities_and_multibyte_text_verbatim() {
    let code = "**a** &amp; \\* <b> | 🦀 é\t[x](y)";
    assert_eq!(blocks(&format!("```\n{code}\n```")), [pair("", code)]);
}
