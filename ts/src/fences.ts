/** Fenced code: the lines that open and close a fence, and what its info string says. */

export interface FenceOpen {
  readonly indent: number;
  readonly marker: string;
  readonly info: string;
}

export interface FenceInfo {
  readonly language: string;
  readonly title: string | undefined;
}

const FENCE_OPEN_RE = /^( {0,3})(`{3,}|~{3,})(.*)$/;
const TITLE_ATTR_RE = /(?:^|[\s{,])(?:title|filename|file)=(?:"([^"]*)"|'([^']*)'|([^\s"'{},]+))/i;
/** An info word that names a file: it has a folder, or a name with an extension. */
const PATH_RE = /^(?:[\w@.+~()[\]-]*[\\/])+[\w@.+~()[\]-]+$|^[\w@+~-]*\.[\w.+-]*[A-Za-z][\w+-]*$/;

export function openFence(line: string): FenceOpen | undefined {
  const match = FENCE_OPEN_RE.exec(line);
  if (match === null) return undefined;
  const marker = match[2] ?? "";
  const info = (match[3] ?? "").trim();
  // A backtick fence has no backtick in its info string: "```a```" is inline code.
  if (marker.startsWith("`") && info.includes("`")) return undefined;
  return { indent: (match[1] ?? "").length, marker, info };
}

/** How many of the fence's own characters make up the whole of `line`; 0 when anything else is on it. */
function markerRun(line: string, marker: string): number {
  const text = line.trim();
  const code = marker.charCodeAt(0);
  for (let i = 0; i < text.length; i += 1) {
    if (text.charCodeAt(i) !== code) return 0;
  }
  return text.length;
}

export function closesFence(line: string, marker: string): boolean {
  return markerRun(line, marker) >= marker.length;
}

/** Whether `line` may be the first characters of the closing fence. */
export function startsFenceClose(line: string, marker: string): boolean {
  const run = markerRun(line, marker);
  return run > 0 && run < marker.length;
}

/**
 * Language and title of an info string: ` ```ts title="src/app.ts" `, ` ```ts src/app.ts `,
 * ` ```ts:src/app.ts ` or a bare ` ```src/app.ts `.
 */
export function parseFenceInfo(info: string): FenceInfo {
  const attr = TITLE_ATTR_RE.exec(info);
  const named = attr?.[1] ?? attr?.[2] ?? attr?.[3];
  const words = (attr === null ? info : info.replace(attr[0], " ")).trim().split(/\s+/);
  let language = words[0] ?? "";
  let path = words.slice(1).find((word) => PATH_RE.test(word));
  const colon = language.indexOf(":");
  if (colon > 0 && PATH_RE.test(language.slice(colon + 1))) {
    path ??= language.slice(colon + 1);
    language = language.slice(0, colon);
  } else if (/[\\/]/.test(language) && PATH_RE.test(language)) {
    path ??= language;
    language = /\.([A-Za-z][\w+-]*)$/.exec(language)?.[1] ?? "";
  }
  // "```{.python .numberLines}" and "```rust,ignore" name their language first.
  language = language.replace(/^\{\s*\.?/, "").replace(/[,{}].*$/, "");
  const title = (named ?? path)?.trim();
  return { language, title: title === undefined || title.length === 0 ? undefined : title };
}
