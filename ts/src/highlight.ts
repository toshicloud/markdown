import * as code from "./highlightCode.js";
import * as data from "./highlightData.js";
import { tokenizeLine, type Grammar, type HighlightedLine, type LineState, type Token } from "./highlightEngine.js";
import * as markup from "./highlightMarkup.js";

/** Every name a fence may give, by the grammar that reads it. */
const LANGUAGES: readonly (readonly [grammar: Grammar, name: string, ...aliases: string[]])[] = [
  [code.typescript, "typescript", "ts", "mts", "cts"],
  [code.tsx, "tsx"],
  [code.javascript, "javascript", "js", "jsx", "mjs", "cjs", "node"],
  [code.rust, "rust", "rs"],
  [code.python, "python", "py", "python3", "pyi"],
  [code.go, "go", "golang"],
  [code.c, "c", "h"],
  [code.cpp, "cpp", "c++", "cxx", "hpp"],
  [code.java, "java"],
  [code.csharp, "csharp", "cs", "c#"],
  [code.php, "php"],
  [code.ruby, "ruby", "rb"],
  [data.shell, "bash", "sh", "shell", "zsh", "fish", "ksh"],
  [data.shellSession, "console", "shell-session", "shellsession", "terminal"],
  [data.json, "json", "jsonc", "json5", "jsonl", "ndjson"],
  [data.yaml, "yaml", "yml"],
  [data.toml, "toml"],
  [data.ini, "ini", "env", "dotenv", "cfg", "conf", "properties"],
  [data.dockerfile, "dockerfile", "docker", "containerfile"],
  [data.sql, "sql", "postgres", "postgresql", "mysql", "sqlite", "psql"],
  [markup.html, "html", "xml", "htm", "xhtml", "svg", "vue", "svelte"],
  [markup.css, "css", "scss", "less"],
  [markup.markdown, "markdown", "md", "mdx"],
  [markup.diff, "diff", "patch"],
];

const byName = new Map(
  LANGUAGES.flatMap(([grammar, id, ...aliases]) => [id, ...aliases].map((name) => [name, { id, grammar }] as const)),
);

function languageOf(tag: string | undefined): { readonly id: string; readonly grammar: Grammar } | undefined {
  return byName.get(tag?.trim().toLowerCase().split(/\s+/)[0] ?? "");
}

/**
 * The language a fence's tag names. An empty or unknown tag, or half of one, has none: its code
 * is not highlighted.
 */
export function resolveSupportedLanguage(tag: string | undefined): string | undefined {
  return languageOf(tag)?.id;
}

/** The tokens of one line and the state to give the next one; nothing for an unknown language. */
export function highlightLine(language: string, line: string, state?: LineState): HighlightedLine | undefined {
  const grammar = languageOf(language)?.grammar;
  return grammar === undefined ? undefined : tokenizeLine(grammar, line, state);
}

export type HighlightedCode = readonly (readonly Token[])[];

/**
 * The lines of one code block that grows at its end. A finished line is tokenized once and stays
 * the same array from then on, and each update costs its new lines and the unfinished one.
 */
export class CodeHighlighter {
  private readonly grammar: Grammar | undefined;
  /** The finished lines, and the text they were read from. */
  private lines: (readonly Token[])[] = [];
  private finished = "";
  private state: LineState | undefined;
  /** Lines tokenized so far: the work done, which tests hold to be linear in the code. */
  tokenized = 0;

  constructor(language: string | undefined) {
    this.grammar = languageOf(language)?.grammar;
  }

  /** The tokens of each line of `code`; nothing for a language without a grammar. */
  update(code: string): HighlightedCode | undefined {
    const { grammar } = this;
    if (grammar === undefined) return undefined;
    if (!code.startsWith(this.finished)) {
      this.lines = [];
      this.finished = "";
      this.state = undefined;
    }
    let at = this.finished.length;
    for (let end = code.indexOf("\n", at); end !== -1; end = code.indexOf("\n", at)) {
      const line = this.read(grammar, code.slice(at, end));
      this.lines.push(line.tokens);
      this.state = line.endState;
      at = end + 1;
    }
    if (at > this.finished.length) this.finished = code.slice(0, at);
    return [...this.lines, this.read(grammar, code.slice(at)).tokens];
  }

  private read(grammar: Grammar, line: string): HighlightedLine {
    this.tokenized += 1;
    return tokenizeLine(grammar, line, this.state);
  }
}
