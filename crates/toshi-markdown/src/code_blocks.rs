use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};

/// A fenced code block of a Markdown document, from [`extract_code_blocks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeBlock {
    /// Its position among the document's fenced blocks, from zero.
    pub index: usize,
    /// The first word of the info string, up to white space or a comma; empty without one.
    pub language: String,
    /// The code between the fences, without the line break before the closing one. `\r\n` is read
    /// as `\n`.
    pub code: String,
}

/// The fenced code blocks of `markdown`, in document order.
///
/// Backtick and tilde fences count at any depth, inside lists and quotes too, and one that is never
/// closed runs to the end of its container. Indented code blocks are left out.
///
/// The code is not sanitized: unlike the rendered [`Line`](crate::Line)s, it can hold terminal
/// escape sequences. Pass it through [`sanitize_terminal_text`](crate::sanitize_terminal_text)
/// before printing it.
///
/// # Examples
///
/// ```
/// use toshi_markdown::extract_code_blocks;
///
/// let blocks = extract_code_blocks("Run:\n\n```rust,no_run\nfn main() {}\n```\n\n~~~\nplain\n~~~\n");
/// assert_eq!(blocks.len(), 2);
/// assert_eq!(blocks[0].language, "rust");
/// assert_eq!(blocks[0].code, "fn main() {}");
/// assert_eq!(blocks[1].index, 1);
/// assert_eq!(blocks[1].language, "");
/// ```
#[must_use]
pub fn extract_code_blocks(markdown: &str) -> Vec<CodeBlock> {
    let mut blocks = Vec::new();
    let mut open: Option<CodeBlock> = None;
    for event in Parser::new_ext(markdown, crate::markdown_options()) {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let language = info
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .next()
                    .unwrap_or_default();
                open = Some(CodeBlock {
                    index: blocks.len(),
                    language: language.to_owned(),
                    code: String::new(),
                });
            }
            Event::Text(text) => {
                if let Some(block) = &mut open {
                    block.code.push_str(&text);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(mut block) = open.take() {
                    // The parser ends every line of code with a break, the last one included.
                    if block.code.ends_with('\n') {
                        block.code.pop();
                        if block.code.ends_with('\r') {
                            block.code.pop();
                        }
                    }
                    blocks.push(block);
                }
            }
            _ => {}
        }
    }
    blocks
}
