/**
 * Highlights code one line at a time. Every line starts in the frame the line above ended in, so
 * a finished line is read once, however long the block grows, and a comment or string opened far
 * above still colours the line being written.
 *
 * A grammar is a set of modes. A mode's rules are searched as one expression; a rule may also ask
 * about the place it matched at (`when`), which keeps the expressions free of lookbehind.
 */

export type Scope =
  | "comment"
  | "constant"
  | "deleted"
  | "emphasis"
  | "function"
  | "heading"
  | "inserted"
  | "keyword"
  | "link"
  | "meta"
  | "property"
  | "string"
  | "strong"
  | "tag"
  | "type"
  | "variable";

export interface Token {
  readonly text: string;
  readonly scope: Scope | undefined;
}

/** Where a rule matched. */
export interface Place {
  readonly line: string;
  readonly at: number;
  readonly end: number;
  /** What the current mode was entered with: a heredoc's word, a string's quote. */
  readonly note: string;
}

export interface Rule {
  /**
   * Has no flags and no back-references. It is tried from every character of a line, before `when`
   * is asked: one that belongs at the line's start says so with `^`.
   */
  readonly match: RegExp;
  readonly when?: (place: Place) => boolean;
  /** Absent, or giving nothing: the mode's own `plain`. */
  readonly scope?: Scope | ((text: string, place: Place) => Scope | undefined);
  /** The mode after the token: one on top of this one, one in its place, or the one below. */
  readonly enter?: string;
  readonly become?: string;
  readonly leave?: true;
  /** What the mode that is entered is told. */
  readonly note?: (text: string, place: Place) => string;
}

export interface Mode {
  readonly rules: readonly Rule[] | ((note: string) => readonly Rule[]);
  /** The scope of whatever no rule matches. */
  readonly plain?: Scope;
  /** The mode ends with its line, unless the line matches `carry`. */
  readonly oneLine?: true;
  readonly carry?: RegExp;
  /** The mode it turns into at the end of its line. */
  readonly then?: string;
  /** Whether a line lies outside the mode, which is then left before the line is read. */
  readonly outside?: (line: string, note: string) => boolean;
}

export interface Grammar {
  readonly root: Mode;
  readonly [mode: string]: Mode;
}

/** A stack of modes. Frames never change, so the end of any line can be kept and resumed. */
export interface LineState {
  readonly mode: string;
  readonly note: string;
  readonly below: LineState | undefined;
  readonly depth: number;
}

export interface HighlightedLine {
  readonly tokens: readonly Token[];
  readonly endState: LineState;
}

/** Longer lines are minified or data: they are drawn plain and leave the state alone. */
export const LONGEST_LINE = 4096;
/** Deeper nesting than anyone writes; past it a mode is no longer entered. */
const DEEPEST_FRAME = 24;
/** Empty matches in a row before the scanner steps over a character itself. */
const MAX_IDLE_STEPS = 4;
/** Compiled modes kept per grammar: their number grows with the notes a text makes up. */
const MAX_CACHED_MODES = 200;

export const START: LineState = { mode: "root", note: "", below: undefined, depth: 0 };

interface Prepared {
  readonly mode: Mode;
  readonly rules: readonly { readonly rule: Rule; readonly here: RegExp }[];
  /** Finds the next place where any of the rules matches. */
  readonly anywhere: RegExp | undefined;
}

const prepared = new WeakMap<Grammar, Map<string, Prepared>>();

function prepare(grammar: Grammar, frame: LineState): Prepared {
  const cache = prepared.get(grammar) ?? new Map<string, Prepared>();
  prepared.set(grammar, cache);
  const key = `${frame.mode} ${frame.note}`;
  const hit = cache.get(key);
  if (hit !== undefined) return hit;

  const mode = grammar[frame.mode] ?? grammar.root;
  const rules = typeof mode.rules === "function" ? mode.rules(frame.note) : mode.rules;
  const entry: Prepared = {
    mode,
    rules: rules.map((rule) => ({ rule, here: new RegExp(rule.match, "y") })),
    anywhere: rules.length === 0 ? undefined : new RegExp(rules.map(({ match }) => `(?:${match.source})`).join("|"), "g"),
  };
  if (cache.size === MAX_CACHED_MODES) cache.clear();
  cache.set(key, entry);
  return entry;
}

function follow(rule: Rule, frame: LineState, text: string, place: Place): LineState {
  if (rule.leave === true) return frame.below ?? frame;
  const mode = rule.enter ?? rule.become;
  if (mode === undefined || (rule.enter !== undefined && frame.depth >= DEEPEST_FRAME)) return frame;
  const note = rule.note?.(text, place) ?? "";
  if (rule.enter !== undefined) return { mode, note, below: frame, depth: frame.depth + 1 };
  return { ...frame, mode, note };
}

function finishLine(grammar: Grammar, line: string, end: LineState): LineState {
  let frame = end;
  while (frame.below !== undefined) {
    const { mode } = prepare(grammar, frame);
    if (mode.then !== undefined) return { ...frame, mode: mode.then };
    if (mode.oneLine !== true || mode.carry?.test(line) === true) return frame;
    frame = frame.below;
  }
  return frame;
}

/** `line` comes without its line break; `state` is the `endState` of the line above. */
export function tokenizeLine(grammar: Grammar, line: string, state: LineState = START): HighlightedLine {
  if (line.length > LONGEST_LINE) return { tokens: [{ text: line, scope: undefined }], endState: state };
  let frame = state;
  while (frame.below !== undefined && prepare(grammar, frame).mode.outside?.(line, frame.note) === true) frame = frame.below;

  const tokens: Token[] = [];
  const add = (text: string, scope: Scope | undefined): void => {
    const last = tokens.at(-1);
    if (text.length === 0) return;
    if (last?.scope === scope && last !== undefined) tokens[tokens.length - 1] = { text: last.text + text, scope };
    else tokens.push({ text, scope });
  };

  let at = 0;
  let idle = 0;
  while (at < line.length) {
    const { mode, rules, anywhere } = prepare(grammar, frame);
    if (anywhere === undefined) break;
    anywhere.lastIndex = at;
    const next = anywhere.exec(line)?.index;
    if (next === undefined) break;
    add(line.slice(at, next), mode.plain);
    at = next;

    const before = frame;
    let step = 0;
    for (const { rule, here } of rules) {
      here.lastIndex = at;
      const text = here.exec(line)?.[0];
      if (text === undefined) continue;
      const place: Place = { line, at, end: at + text.length, note: frame.note };
      if (rule.when?.(place) === false) continue;
      add(text, (typeof rule.scope === "function" ? rule.scope(text, place) : rule.scope) ?? mode.plain);
      frame = follow(rule, frame, text, place);
      step = text.length;
      break;
    }
    idle = step === 0 ? idle + 1 : 0;
    // Every rule declined the place, or empty matches keep trading modes there.
    if (step === 0 && (frame === before || idle > MAX_IDLE_STEPS)) {
      add(line.charAt(at), mode.plain);
      step = 1;
      idle = 0;
    }
    at += step;
  }
  add(line.slice(at), prepare(grammar, frame).mode.plain);
  return { tokens, endState: finishLine(grammar, line, frame) };
}
