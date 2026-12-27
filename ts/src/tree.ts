/** Rows of a ` ```tree ` fence: guides, name and comment set apart so each is drawn in its own weight. */

export interface TreeRow {
  /** Indentation and box characters before the name, as written. */
  readonly guide: string;
  readonly name: string;
  readonly directory: boolean;
  /** Spaces that line this row's comment up with the others; empty without a comment. */
  readonly gap: string;
  readonly comment: string;
}

const GUIDE_RE = /^(?:[ \t\u00a0]|[│┃|](?=[ \t\u00a0]|$)|[├└┣┗╰][─━]*|[|`+]--+)*/;
/** From the last space before the comment: a longer run is trimmed off the name, not searched for. */
const COMMENT_RE = /\s(?:#|\/\/|←|<-)(?:\s|$)/;
/** A comment past this column follows its own name instead of pushing every other comment right. */
const MAX_COMMENT_COLUMN = 56;

export function parseTree(source: string): readonly TreeRow[] {
  const rows = source.split("\n").flatMap((line) => {
    if (line.trim() === "") return [];
    const guide = GUIDE_RE.exec(line)?.[0] ?? "";
    const entry = line.slice(guide.length).trimEnd();
    const comment = COMMENT_RE.exec(entry);
    if (comment === null) return [{ guide, name: entry, comment: "" }];
    return [{ guide, name: entry.slice(0, comment.index).trimEnd(), comment: entry.slice(comment.index).trim() }];
  });
  let column = 0;
  for (const row of rows) {
    const width = row.guide.length + row.name.length;
    if (row.comment.length > 0 && width <= MAX_COMMENT_COLUMN) column = Math.max(column, width);
  }
  return rows.map((row, i) => {
    const width = row.guide.length + row.name.length;
    const next = rows[i + 1];
    return {
      ...row,
      directory: /[\\/]$/.test(row.name) || (next !== undefined && next.guide.length > row.guide.length),
      gap: row.comment.length === 0 ? "" : " ".repeat(Math.max(0, column - width) + 2),
    };
  });
}
