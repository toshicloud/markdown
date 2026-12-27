/** The AST the Markdown modules share: what the parser makes and a renderer draws. */

/** How much of a block is still being written; anything but `"done"` lets the parser heal its end. */
export type Tail =
  /** Finished text: parsed verbatim. */
  | "done"
  /** Every line is complete, but the next one may still belong to the block. */
  | "line"
  /** The last line itself is still being written. */
  | "partial";

interface Emphasis<K extends string> {
  readonly kind: K;
  readonly children: readonly Inline[];
}

export type Inline =
  | { readonly kind: "text"; readonly text: string }
  | { readonly kind: "code"; readonly text: string }
  | Emphasis<"strong">
  | Emphasis<"em">
  | Emphasis<"del">
  | {
      readonly kind: "link";
      /** The address as written; the renderer decides whether its scheme is safe. */
      readonly href: string;
      readonly children: readonly Inline[];
      /** The address is still streaming in, so it must not be clickable yet. */
      readonly pending: boolean;
    };

/** Link reference definitions by normalized label. */
export type LinkRefs = ReadonlyMap<string, string>;

export const ALERT_KINDS = ["note", "tip", "important", "warning", "caution"] as const;
export type AlertKind = (typeof ALERT_KINDS)[number];

export type CellAlign = "left" | "center" | "right" | undefined;

export interface ListItem {
  /** `undefined` for an ordinary item, else whether the task is checked. */
  readonly checked: boolean | undefined;
  readonly blocks: readonly MarkdownBlock[];
}

/** Text whose end may still be streaming (`tail` is absent once it is settled). */
interface Prose {
  readonly text: string;
  readonly tail?: "line" | "partial";
}

export type MarkdownBlock = { readonly id: string } & (
  | ({ readonly kind: "heading"; readonly level: number } & Prose)
  | ({ readonly kind: "paragraph" } & Prose)
  | { readonly kind: "blockquote"; readonly blocks: readonly MarkdownBlock[] }
  | {
      readonly kind: "alert";
      readonly alert: AlertKind;
      readonly title: string;
      readonly blocks: readonly MarkdownBlock[];
    }
  | {
      readonly kind: "list";
      readonly ordered: boolean;
      readonly start: number;
      /** No blank line between its items: their paragraphs are drawn without margins. */
      readonly tight: boolean;
      readonly items: readonly ListItem[];
    }
  | {
      readonly kind: "table";
      readonly align: readonly CellAlign[];
      readonly header: readonly string[];
      readonly rows: readonly (readonly string[])[];
    }
  | {
      readonly kind: "details";
      readonly summary: string;
      readonly open: boolean;
      readonly blocks: readonly MarkdownBlock[];
    }
  | { readonly kind: "rule" }
  | {
      readonly kind: "code";
      readonly language: string;
      readonly title?: string;
      readonly code: string;
      readonly closed: boolean;
    }
);

export type BlockOf<K extends MarkdownBlock["kind"]> = Extract<MarkdownBlock, { readonly kind: K }>;
