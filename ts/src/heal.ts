import { closesFence, openFence } from "./fences.js";

/**
 * Holds back the last line of a streaming text while all it shows is syntax. A lone `-` under a
 * paragraph would turn it into a heading for a frame, `##` and `1.` flash as empty blocks, and
 * `|---` or `> [!WARN` print as text before they become a table or an alert.
 *
 * Text left open inside a line (`**bo`, `[docs](https://exa`) is the inline parser's to close.
 */

/** A longer line has words in it. */
const MAX_BARE_MARKER = 15;

/** The quotes and list items a line stands in, by their markers. */
const CONTAINERS = String.raw`(?:[ \t]|>|[-*+][ \t]|\d{1,9}[.)][ \t])*`;
const CONTAINERS_RE = new RegExp(`^${CONTAINERS}`);
const BARE_MARKER_RE = new RegExp(String.raw`^${CONTAINERS}(?:[-*_+=]+|#{1,6}|\d{1,9}[.)]?|\[[ xX]?\]?)?[ \t]*$`);
const PARTIAL_ALERT_RE = /^[ \t]*(?:>[ \t]?)+\[(?:![A-Za-z]{0,12})?$/;
/** A fence's opening line, whole or not: its language and title are only known at its end. */
const PARTIAL_FENCE_RE = new RegExp(String.raw`^${CONTAINERS}(?:${"`"}{1,2}|~{1,2}|${"`"}{3,}[^${"`"}]*|~{3,}.*)$`);
const PARTIAL_DELIMITER_RE = /^[ \t>]*[|:-][|:\- \t]*$/;
const HTML_TAGS = ["<details", "</details>", "<summary", "</summary>"] as const;

function isPartialTag(line: string): boolean {
  const text = line.replace(/^[ \t>]+/, "").toLowerCase();
  if (!text.startsWith("<") || text.includes(">")) return false;
  return HTML_TAGS.some((tag) => tag.startsWith(text) || text.startsWith(`${tag} `));
}

function isPartialDelimiter(line: string, above: string): boolean {
  return PARTIAL_DELIMITER_RE.test(line) && above.includes("|") && !PARTIAL_DELIMITER_RE.test(above);
}

/** The marker of the fence that is open after `line`, whatever quote or list item holds it. */
export function fenceAfter(open: string | undefined, line: string): string | undefined {
  if (!/`{3}|~{3}/.test(line)) return open;
  const text = line.replace(/^[ \t]*(?:>[ \t]?)*/, "");
  if (open !== undefined) return closesFence(text, open) ? undefined : open;
  return openFence(text.replace(CONTAINERS_RE, ""))?.marker;
}

function endsInFence(text: string): boolean {
  if (!/`{3}|~{3}/.test(text)) return false;
  let open: string | undefined;
  for (const line of text.split("\n")) open = fenceAfter(open, line);
  return open !== undefined;
}

/** `text` (a run of whole top-level blocks), without a last line that is only syntax so far. */
export function holdBackTail(text: string): string {
  const start = text.lastIndexOf("\n") + 1;
  const line = text.slice(start);
  if (line.length === 0) return text;
  const above = text.slice(0, start).split("\n").at(-2) ?? "";
  const held =
    (line.length <= MAX_BARE_MARKER && BARE_MARKER_RE.test(line)) ||
    PARTIAL_ALERT_RE.test(line) ||
    PARTIAL_FENCE_RE.test(line) ||
    isPartialTag(line) ||
    (start > 0 && isPartialDelimiter(line, above));
  // In a fence every line is code, a `-` in a patch as much as any.
  return held && !endsInFence(text.slice(0, start)) ? text.slice(0, start) : text;
}
