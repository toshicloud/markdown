import { blockId, buildBlock, scanBlock } from "./blocks.js";
import { closesFence, openFence, startsFenceClose } from "./fences.js";
import { holdBackTail } from "./heal.js";
import type { LinkRefs, MarkdownBlock, Tail } from "./types.js";

export interface PrefixFreezeResult {
  /** Blocks that no longer change, each the same object from one update to the next. */
  readonly committed: readonly MarkdownBlock[];
  /** The block still being written; `undefined` once the text is final. */
  readonly tail: MarkdownBlock | undefined;
}

export interface SplitResult extends PrefixFreezeResult {
  /** The committed blocks and the tail. */
  readonly blocks: readonly MarkdownBlock[];
  /** The document's link definitions: the same map until one is added or changed. */
  readonly refs: LinkRefs;
}

/** A top-level block with the lines it was made from. */
interface Piece {
  readonly id: string;
  readonly source: string;
  readonly tail: Tail;
  /** Where it ends: an offset into the text and the number of the line after it. */
  readonly end: number;
  readonly endLine: number;
  /** Nothing for link definitions. */
  readonly block: MarkdownBlock | undefined;
  readonly definitions: readonly (readonly [label: string, href: string])[];
}

/** An unindented top-level fence the text ends inside. */
interface OpenFence {
  readonly marker: string;
  readonly bodyStart: number;
  /** The start of the first line not yet known to be code. */
  scanned: number;
}

/**
 * Blocks at the end that an update builds anew: a new line can change the block it lands in, and
 * can merge that one into its neighbour above.
 */
const REOPENED = 2;
const EMPTY: SplitResult = { blocks: [], committed: [], tail: undefined, refs: new Map() };

/** The source each settled block was made from. */
const sources = new WeakMap<MarkdownBlock, string>();

/** How many characters two versions of a text start with in common. */
function sharedLength(before: string, after: string): number {
  let shared = 0;
  while (shared < before.length && before[shared] === after[shared]) shared += 1;
  return shared;
}

/**
 * Splits a text that grows at its end into blocks. Each update reads the new characters and the
 * last two blocks, never the reply above them; a fence still open costs only its new lines.
 */
export class MarkdownSplitter {
  private text = "";
  private streaming = false;
  private pieces: readonly Piece[] = [];
  private fence: OpenFence | undefined;
  private definitions = "";
  private result: SplitResult = EMPTY;
  /** Characters read so far: the work done, which tests hold to be linear in the text. */
  scanned = 0;

  update(source: string, streaming: boolean): SplitResult {
    const text = source.includes("\r") ? source.replace(/\r\n?/g, "\n") : source;
    const grown = text.startsWith(this.text);
    if (grown && text.length === this.text.length && streaming === this.streaming) return this.result;
    const shared = grown ? this.text.length : sharedLength(this.text, text);
    this.text = text;
    this.streaming = streaming;
    if (grown && streaming && this.growFence()) return this.result;
    this.split(shared);
    return this.result;
  }

  /** The text ended inside a fence and still does: only its code grows. */
  private growFence(): boolean {
    const { fence, text } = this;
    const piece = this.pieces.at(-1);
    if (fence === undefined || piece?.block?.kind !== "code") return false;
    this.scanned += text.length - fence.scanned;
    for (let end = text.indexOf("\n", fence.scanned); end !== -1; end = text.indexOf("\n", fence.scanned)) {
      if (closesFence(text.slice(fence.scanned, end), fence.marker)) return false;
      fence.scanned = end + 1;
    }
    const last = text.slice(fence.scanned);
    if (closesFence(last, fence.marker)) return false;
    // Neither the line break before the next line nor half a closing fence is the code's yet.
    const whole = last.length > 0 && !startsFenceClose(last, fence.marker);
    const end = whole ? text.length : Math.max(fence.bodyStart, fence.scanned - 1);
    const block: MarkdownBlock = { ...piece.block, code: text.slice(fence.bodyStart, end) };
    this.publish([...this.pieces.slice(0, -1), { ...piece, block }]);
    return true;
  }

  private split(shared: number): void {
    const { text, streaming } = this;
    const same = this.pieces.filter((piece) => piece.end <= shared);
    const kept = same.slice(0, Math.max(0, Math.min(same.length, this.pieces.length - REOPENED)));
    const reopened = new Map(this.pieces.slice(kept.length).map((piece) => [piece.id, piece]));
    const last = kept.at(-1);
    const from = last?.end ?? 0;
    const firstLine = last?.endLine ?? 0;

    this.scanned += text.length - from;
    const rest = streaming ? holdBackTail(text.slice(from)) : text.slice(from);
    const lines = rest.split("\n");
    const complete = lines.at(-1) === "";
    if (complete) lines.pop();
    const open: Tail = !streaming ? "done" : complete ? "line" : "partial";

    this.fence = undefined;
    const pieces: Piece[] = [...kept];
    let offset = from;
    for (let i = 0; i < lines.length; ) {
      const line = lines[i] ?? "";
      if (line.trim().length === 0) {
        offset += line.length + 1;
        i += 1;
        continue;
      }
      const { kind, end } = scanBlock(lines, i);
      // Joined anew, line break included: a slice would keep the whole reply it was cut from alive.
      const source = [...lines.slice(i, end), ""].join("\n");
      const id = blockId(kind, firstLine + i);
      const tail = end === lines.length ? open : "done";
      const start = offset;
      offset += source.length;
      const position = { end: Math.min(offset, from + rest.length), endLine: firstLine + end };
      const prior = reopened.get(id);
      if (prior !== undefined && prior.source === source && prior.tail === tail && !isGrowing(prior)) {
        pieces.push({ ...prior, ...position });
      } else {
        const definitions: (readonly [string, string])[] = [];
        const made = buildBlock(kind, source.slice(0, -1).split("\n"), id, tail, 0, { definitions });
        const block = prior?.block !== undefined && sameCode(prior.block, made) ? prior.block : made;
        if (block !== undefined && tail === "done") sources.set(block, source);
        pieces.push({ id, source, tail, ...position, block, definitions });
        const fence = openFence(line);
        const opened = i + 1 < lines.length || complete;
        if (streaming && opened && fence?.indent === 0 && block?.kind === "code" && !block.closed) {
          const bodyStart = start + line.length + 1;
          this.fence = { marker: fence.marker, bodyStart, scanned: bodyStart };
        }
      }
      i = end;
    }
    this.publish(pieces);
  }

  private publish(pieces: readonly Piece[]): void {
    this.pieces = pieces;
    const blocks = pieces.flatMap((piece) => piece.block ?? []);
    const tail = this.streaming ? pieces.at(-1)?.block : undefined;
    const definitions = pieces.flatMap((piece) => piece.definitions);
    const key = JSON.stringify(definitions);
    let { refs } = this.result;
    if (key !== this.definitions) {
      this.definitions = key;
      // The first definition of a label wins.
      refs = new Map(definitions.toReversed());
    }
    this.result = { blocks, committed: tail === undefined ? blocks : blocks.slice(0, -1), tail, refs };
  }
}

/** While a fence grows its block does, and the piece's source stays what it was when it opened. */
function isGrowing(piece: Piece): boolean {
  return piece.block?.kind === "code" && !piece.block.closed;
}

/** So a fence's block is compared by what it shows. */
function sameCode(a: MarkdownBlock, b: MarkdownBlock | undefined): boolean {
  return (
    a.kind === "code" &&
    b?.kind === "code" &&
    a.language === b.language &&
    a.title === b.title &&
    a.closed === b.closed &&
    a.code === b.code
  );
}

/**
 * One text split from scratch. Blocks of `previous` (an earlier call's `committed`) that read the
 * same are handed back as the same objects.
 */
export function splitStreamingMarkdown(
  source: string,
  streaming: boolean,
  previous: readonly MarkdownBlock[] = [],
): PrefixFreezeResult {
  const { committed, tail } = new MarkdownSplitter().update(source, streaming);
  const known = new Map(previous.map((block) => [block.id, block]));
  const reuse = (block: MarkdownBlock): MarkdownBlock => {
    const prior = known.get(block.id);
    const text = prior === undefined ? undefined : sources.get(prior);
    return prior !== undefined && text !== undefined && text === sources.get(block) ? prior : block;
  };
  return { committed: committed.map(reuse), tail };
}
