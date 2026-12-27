import { fireEvent } from "@solidjs/testing-library";
import { flush } from "solid-js";

/** Pointer-down then click, like a real user, flushing Solid effects after each step. */
export function click(el: Element): void {
  fireEvent.pointerDown(el);
  flush();
  fireEvent.click(el);
  flush();
}

/** Flush effects and drain microtasks. */
export async function settle(): Promise<void> {
  flush();
  await Promise.resolve();
  await Promise.resolve();
  flush();
  await Promise.resolve();
  flush();
}

export function byText<T extends Element = Element>(container: ParentNode, selector: string, text: string): T {
  const el = [...container.querySelectorAll<T>(selector)].find((candidate) => candidate.textContent?.trim() === text);
  if (el === undefined) throw new Error("no " + selector + ' with text "' + text + '"');
  return el;
}
