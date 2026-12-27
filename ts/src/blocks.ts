import { closesFence, openFence, parseFenceInfo, startsFenceClose } from "./fences.js";
import { fenceAfter } from "./heal.js";
import { normalizeLabel, unescapeText } from "./inline.js";
import { ALERT_KINDS, type AlertKind, type CellAlign, type ListItem, type MarkdownBlock, type Tail } from "./types.js";

/**
 * Block-level GFM over lines, in two steps: `scanBlock` finds where the block that starts on a
 * line ends, `buildBlock` makes it. Both read only the lines from that start, so a splitter may
 * resume at any block's first line and get what a parse of the whole text gives.
 */

/** Quotes, lists and details nest this deep; past it their source is drawn as a paragraph. */
const MAX_DEPTH = 16;
/** Empty cells a table's short rows are filled up with; a text that wants more is not a table. */
const MAX_FILLED_CELLS = 1000;

export type BlockKind = MarkdownBlock["kind"] | "definition";
type ScanKind = Exclude<BlockKind, "alert"> | "setext" | "indented";

export interface Extent {
  readonly kind: ScanKind;
  /** The line after the block's last. */
  readonly end: number;
}

export interface BuildContext {
  /** Link definitions found while building, in document order. */
  readonly definitions: (readonly [label: string, href: string])[];
}

interface Marker {
  readonly ordered: boolean;
  /** The bullet, or the character after the number: another one starts another list. */
  readonly delimiter: string;
  readonly start: number;
  readonly indent: number;
  /** The column the item's text starts at. */
  readonly content: number;
  readonly rest: string;
}

const HEADING_RE = /^ {0,3}(#{1,6})(?=[ \t]|$)(.*)$/;
const RULE_RE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const SETEXT_RE = /^ {0,3}(=+|-+)[ \t]*$/;
const QUOTE_RE = /^ {0,3}> ?/;
// The text after a run of white space starts with something else, so the run is never split two ways.
const ITEM_RE = /^( {0,3})(?:([-*+])|(\d{1,9})([.)]))(?:([ \t]+)([^ \t\r\n\u2028\u2029].*)?)?$/;
const TASK_RE = /^\[([ xX])\][ \t]+(?=\S)/;
const DELIMITER_CELL_RE = /^:?-+:?$/;
const DETAILS_RE = /^ {0,3}<details(?:\s[^>]*)?>/i;
const DEFINITION_RE =
  /^ {0,3}\[(?!\^)((?:[^[\]\\]|\\.)+)\]:[ \t]*(?:<([^<>]*)>|([^\s<]\S*))(?:[ \t]+(?:"[^"]*"|'[^']*'|\([^()]*\)))?[ \t]*$/;
const ALERT_RE = /^[ \t]*\[!([A-Za-z]+)\][ \t]*([^ \t\r\n\u2028\u2029].*)?$/;

const isBlank = (line: string): boolean => line.trim().length === 0;

/** Leading white space as spaces: a tab fills up to the next tab stop, four columns apart. */
function expandIndent(line: string): string {
  const lead = /^[ \t]*/.exec(line)?.[0] ?? "";
  if (!lead.includes("\t")) return line;
  const stops = lead.split("\t");
  const last = stops.pop() ?? "";
  return stops.map((run) => run.padEnd((Math.floor(run.length / 4) + 1) * 4)).join("") + last + line.slice(lead.length);
}

function indentOf(line: string): number {
  const text = expandIndent(line);
  return text.length - text.replace(/^ +/, "").length;
}

/** `line` moved left by `columns`, or by as much as it is indented. */
function dedent(line: string, columns: number): string {
  const indent = Math.min(columns, indentOf(line));
  return indent === 0 ? line : expandIndent(line).slice(indent);
}

function parseMarker(line: string): Marker | undefined {
  const match = ITEM_RE.exec(line);
  if (match === null) return undefined;
  const [, lead = "", bullet, digits = "", after = "", space = "", rest = ""] = match;
  const indent = lead.length;
  const width = indent + (bullet === undefined ? digits.length + 1 : 1);
  // Text five or more columns in is indented code one column after the marker.
  const gap = indentOf(line.slice(0, width).replace(/[^\t]/g, " ") + space) - width;
  const wide = gap > 4;
  return {
    ordered: bullet === undefined,
    delimiter: bullet ?? after,
    start: bullet === undefined ? Number.parseInt(digits, 10) : 1,
    indent,
    content: width + (rest.length === 0 || wide ? 1 : gap),
    rest: wide ? " ".repeat(gap - 1) + rest : rest,
  };
}

/** Cells of a table row: `\|` is a pipe in a cell, in code too. */
function splitRow(line: string): string[] {
  const cells: string[] = [];
  let text = line.trim();
  if (text.startsWith("|")) text = text.slice(1);
  let cell = "";
  for (let i = 0; i < text.length; i += 1) {
    const char = text.charAt(i);
    if (char === "\\" && i + 1 < text.length) {
      const next = text.charAt(i + 1);
      cell += next === "|" ? "|" : char + next;
      i += 1;
    } else if (char === "|") {
      cells.push(cell.trim());
      cell = "";
    } else {
      cell += char;
    }
  }
  if (cell.trim().length > 0) cells.push(cell.trim());
  return cells;
}

function tableAlign(header: string, delimiter: string | undefined): CellAlign[] | undefined {
  if (delimiter === undefined || !header.includes("|") || !/^[ \t]*[|:-][|:\- \t]*$/.test(delimiter)) return undefined;
  const cells = splitRow(delimiter);
  if (!delimiter.includes("|") || !cells.every((cell) => DELIMITER_CELL_RE.test(cell))) return undefined;
  if (cells.length === 0 || cells.length !== splitRow(header).length) return undefined;
  return cells.map((cell) => {
    if (cell.endsWith(":")) return cell.startsWith(":") ? "center" : "right";
    return cell.startsWith(":") ? "left" : undefined;
  });
}

/** Whether a line starts a block that ends the paragraph above it. */
function interrupts(lines: readonly string[], i: number): boolean {
  const line = lines[i] ?? "";
  if (HEADING_RE.test(line) || RULE_RE.test(line) || QUOTE_RE.test(line) || DETAILS_RE.test(line)) return true;
  if (openFence(line) !== undefined) return true;
  const marker = parseMarker(line);
  if (marker !== undefined && marker.rest.length > 0 && marker.start === 1) return true;
  return tableAlign(line, lines[i + 1]) !== undefined;
}

function scanQuote(lines: readonly string[], from: number): number {
  let fence: string | undefined;
  /** The line above is paragraph text, which the next may go on without its `>`. */
  let paragraph = false;
  let i = from;
  for (; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    if (QUOTE_RE.test(line)) {
      const text = line.replace(QUOTE_RE, "");
      const before = fence;
      fence = fenceAfter(fence, text);
      paragraph = before === undefined && fence === undefined && !isBlank(text) && !HEADING_RE.test(text) && !RULE_RE.test(text);
    } else if (!paragraph || isBlank(line) || interrupts(lines, i)) {
      break;
    }
  }
  return i;
}

/** The list that starts at `from`: where each of its items starts, and the line after the last. */
function scanList(lines: readonly string[], from: number): { readonly end: number; readonly items: readonly (readonly [number, Marker])[] } {
  const items: (readonly [number, Marker])[] = [];
  let first: Marker | undefined;
  let content = 0;
  let fence: string | undefined;
  let blank = false;
  let end = from;
  for (let i = from; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    if (isBlank(line)) {
      blank = true;
      continue;
    }
    if (first !== undefined && indentOf(line) >= content) {
      fence = fenceAfter(fence, line);
    } else {
      const marker = RULE_RE.test(line) ? undefined : parseMarker(line);
      if (marker !== undefined && (first === undefined || (marker.ordered === first.ordered && marker.delimiter === first.delimiter))) {
        first ??= marker;
        content = marker.content;
        fence = fenceAfter(undefined, marker.rest);
        items.push([i, marker]);
      } else if (blank || fence !== undefined || interrupts(lines, i)) {
        break;
      }
    }
    blank = false;
    end = i + 1;
  }
  return { end, items };
}

function scanDetails(lines: readonly string[], from: number): { readonly end: number; readonly closed: boolean } {
  let depth = 0;
  let fence: string | undefined;
  for (let i = from; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    const inFence = fence !== undefined;
    fence = fenceAfter(fence, line);
    if (inFence || fence !== undefined) continue;
    for (const tag of line.replace(/`[^`]*`/g, "").matchAll(/<(\/?)details\b/gi)) depth += tag[1] === "/" ? -1 : 1;
    if (depth <= 0) return { end: i + 1, closed: true };
  }
  return { end: lines.length, closed: false };
}

/** The block that starts at line `i`, which is not blank. */
export function scanBlock(lines: readonly string[], i: number): Extent {
  const line = lines[i] ?? "";
  const fence = openFence(line);
  if (fence !== undefined) {
    for (let j = i + 1; j < lines.length; j += 1) {
      if (closesFence(lines[j] ?? "", fence.marker)) return { kind: "code", end: j + 1 };
    }
    return { kind: "code", end: lines.length };
  }
  if (indentOf(line) >= 4) {
    let end = i + 1;
    for (let j = i + 1; j < lines.length; j += 1) {
      const next = lines[j] ?? "";
      if (isBlank(next)) continue;
      if (indentOf(next) < 4) break;
      end = j + 1;
    }
    return { kind: "indented", end };
  }
  if (HEADING_RE.test(line)) return { kind: "heading", end: i + 1 };
  if (RULE_RE.test(line)) return { kind: "rule", end: i + 1 };
  if (QUOTE_RE.test(line)) return { kind: "blockquote", end: scanQuote(lines, i) };
  if (DETAILS_RE.test(line)) return { kind: "details", end: scanDetails(lines, i).end };
  if (parseMarker(line) !== undefined) return { kind: "list", end: scanList(lines, i).end };
  if (DEFINITION_RE.test(line)) {
    let end = i + 1;
    while (end < lines.length && DEFINITION_RE.test(lines[end] ?? "")) end += 1;
    return { kind: "definition", end };
  }
  if (tableAlign(line, lines[i + 1]) !== undefined) {
    let end = i + 2;
    while (end < lines.length && !isBlank(lines[end] ?? "") && !interrupts(lines, end)) end += 1;
    return { kind: "table", end };
  }
  for (let j = i + 1; j < lines.length; j += 1) {
    const next = lines[j] ?? "";
    if (isBlank(next)) return { kind: "paragraph", end: j };
    if (SETEXT_RE.test(next)) return { kind: "setext", end: j + 1 };
    if (interrupts(lines, j)) return { kind: "paragraph", end: j };
  }
  return { kind: "paragraph", end: lines.length };
}

const ID_PREFIX: Readonly<Record<ScanKind, string>> = {
  blockquote: "q",
  code: "c",
  definition: "ref",
  details: "d",
  heading: "h",
  indented: "c",
  list: "l",
  paragraph: "p",
  rule: "r",
  setext: "h",
  table: "t",
};

/** A block keeps its id while it grows: it is named after its kind and the line it starts on. */
export function blockId(kind: ScanKind, line: number): string {
  return `${ID_PREFIX[kind]}-${line}`;
}

interface Children {
  readonly blocks: readonly MarkdownBlock[];
  /** A blank line stands between two of them. */
  readonly spaced: boolean;
}

function buildChildren(lines: readonly string[], tail: Tail, depth: number, context: BuildContext): Children {
  const blocks: MarkdownBlock[] = [];
  let spaced = false;
  let previousEnd = 0;
  for (let i = 0; i < lines.length; ) {
    if (isBlank(lines[i] ?? "")) {
      i += 1;
      continue;
    }
    const { kind, end } = scanBlock(lines, i);
    if (blocks.length > 0 && i > previousEnd) spaced = true;
    const block = buildBlock(kind, lines.slice(i, end), blockId(kind, i), end === lines.length ? tail : "done", depth, context);
    if (block !== undefined) blocks.push(block);
    previousEnd = end;
    i = end;
  }
  return { blocks, spaced };
}

function prose(text: string, tail: Tail): { readonly text: string; readonly tail?: "line" | "partial" } {
  return tail === "done" ? { text } : { text, tail };
}

function buildCode(id: string, lines: readonly string[], tail: Tail): MarkdownBlock {
  const fence = openFence(lines[0] ?? "");
  const marker = fence?.marker ?? "```";
  const last = lines.at(-1) ?? "";
  const closed = lines.length > 1 && closesFence(last, marker);
  const partialClose = !closed && tail === "partial" && lines.length > 1 && startsFenceClose(last, marker);
  const body = lines.slice(1, closed || partialClose ? -1 : undefined);
  const indent = fence?.indent ?? 0;
  const { language, title } = parseFenceInfo(fence?.info ?? "");
  const code = (indent > 0 ? body.map((line) => dedent(line, indent)) : body).join("\n");
  return { id, kind: "code", language, ...(title === undefined ? {} : { title }), code, closed };
}

function buildQuote(id: string, lines: readonly string[], tail: Tail, depth: number, context: BuildContext): MarkdownBlock {
  const inner = lines.map((line) => line.replace(QUOTE_RE, ""));
  const marker = ALERT_RE.exec(inner[0] ?? "");
  const name = marker?.[1]?.toLowerCase();
  const alert: AlertKind | undefined = ALERT_KINDS.find((kind) => kind === name);
  if (alert === undefined) {
    return { id, kind: "blockquote", blocks: buildChildren(inner, tail, depth + 1, context).blocks };
  }
  const { blocks } = buildChildren(inner.slice(1), tail, depth + 1, context);
  return { id, kind: "alert", alert, title: (marker?.[2] ?? "").trim(), blocks };
}

function buildList(id: string, lines: readonly string[], tail: Tail, depth: number, context: BuildContext): MarkdownBlock {
  const { items: starts } = scanList(lines, 0);
  let tight = true;
  const items = starts.map(([start, marker], index): ListItem => {
    const next = starts[index + 1]?.[0];
    const own = lines.slice(start, next);
    if (next !== undefined && isBlank(own.at(-1) ?? "")) tight = false;
    const task = TASK_RE.exec(marker.rest);
    const first = task === null ? marker.rest : marker.rest.slice(task[0].length);
    const inner = [first, ...own.slice(1).map((line) => dedent(line, marker.content))];
    const children = buildChildren(inner, next === undefined ? tail : "done", depth + 1, context);
    if (children.spaced) tight = false;
    return { checked: task === null ? undefined : task[1] !== " ", blocks: children.blocks };
  });
  const first = starts[0]?.[1];
  return { id, kind: "list", ordered: first?.ordered ?? false, start: first?.start ?? 1, tight, items };
}

function buildTable(id: string, lines: readonly string[], tail: Tail): MarkdownBlock {
  const align = tableAlign(lines[0] ?? "", lines[1]) ?? [];
  // A row is drawn once its line is whole; until then its last cells would jump about.
  const rows = lines.slice(2, tail === "partial" && lines.length > 2 ? -1 : undefined).map(splitRow);
  // A wide header over many short rows would make far more cells than the text has characters.
  const filled = rows.reduce((sum, cells) => sum + Math.max(0, align.length - cells.length), 0);
  if (filled > MAX_FILLED_CELLS) return { id, kind: "paragraph", ...prose(lines.join("\n"), tail) };
  return {
    id,
    kind: "table",
    align,
    header: splitRow(lines[0] ?? ""),
    rows: rows.map((cells) => align.map((_, column) => cells[column] ?? "")),
  };
}

function buildDetails(id: string, lines: readonly string[], tail: Tail, depth: number, context: BuildContext): MarkdownBlock {
  const { closed } = scanDetails(lines, 0);
  const source = lines.join("\n");
  const opening = DETAILS_RE.exec(source)?.[0] ?? "";
  let body = source.slice(opening.length);
  if (closed) {
    const close = [...body.matchAll(/<\/details\s*>/gi)].at(-1);
    if (close !== undefined) {
      // Text after the closing tag on its line is not dropped with it.
      body = `${body.slice(0, close.index)}\n\n${body.slice(close.index + close[0].length)}`;
    }
  }
  const whole = /^\s*<summary(?:\s[^>]*)?>([\s\S]*?)<\/summary\s*>/i.exec(body);
  const summary = whole ?? /^\s*<summary(?:\s[^>]*)?>(.*)/i.exec(body);
  if (summary !== null) body = body.slice(summary[0].length);
  // Half of its closing tag is not the summary's text.
  const title = (summary?.[1] ?? "").replace(tail === "partial" ? /<\/?[a-z]*$/i : /$^/, "");
  return {
    id,
    kind: "details",
    summary: title.replace(/<\/?(?:b|strong|i|em|code|h[1-6])>/gi, "").replace(/\s+/g, " ").trim(),
    open: /\sopen(?=[\s=>])/i.test(opening),
    blocks: buildChildren(body.split("\n"), closed ? "done" : tail, depth + 1, context).blocks,
  };
}

/** The block `scanBlock` found on `lines`; nothing for link definitions, which only fill `context`. */
export function buildBlock(
  kind: ScanKind,
  lines: readonly string[],
  id: string,
  tail: Tail,
  depth: number,
  context: BuildContext,
): MarkdownBlock | undefined {
  if (depth >= MAX_DEPTH) return { id, kind: "paragraph", ...prose(lines.join("\n"), tail) };
  switch (kind) {
    case "heading": {
      const match = HEADING_RE.exec(lines[0] ?? "");
      const text = (match?.[2] ?? "").trim().replace(/(?:^|[ \t]+)#+$/, "");
      return { id, kind, level: match?.[1]?.length ?? 1, ...prose(text, tail) };
    }
    case "setext": {
      const level = (lines.at(-1) ?? "").includes("=") ? 1 : 2;
      return { id, kind: "heading", level, text: lines.slice(0, -1).join("\n").trim() };
    }
    case "rule":
      return { id, kind };
    case "code":
      return buildCode(id, lines, tail);
    case "indented":
      return { id, kind: "code", language: "", code: lines.map((line) => dedent(line, 4)).join("\n"), closed: true };
    case "blockquote":
      return buildQuote(id, lines, tail, depth, context);
    case "list":
      return buildList(id, lines, tail, depth, context);
    case "table":
      return buildTable(id, lines, tail);
    case "details":
      return buildDetails(id, lines, tail, depth, context);
    case "definition":
      for (const line of lines) {
        const match = DEFINITION_RE.exec(line);
        if (match !== null) {
          context.definitions.push([normalizeLabel(match[1] ?? ""), unescapeText(match[2] ?? match[3] ?? "")]);
        }
      }
      return undefined;
    case "paragraph":
      return { id, kind, ...prose(lines.join("\n"), tail) };
  }
}
