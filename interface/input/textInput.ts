import type { AdlerNode } from "../nodes/props.ts";
import { createEffect, onCleanup } from "../core/signals.ts";

export interface EditedText {
  text: string;
  caret: number;
  anchor: number;
  /** Passwords aren’t shown to input methods. */
  secret?: boolean;
}

/** What an input method did. Apply it in this order. */
export interface Composition {
  /** How much to remove on either side of the caret. */
  before: number;
  after: number;
  /** Text to insert. */
  commit: string;
  /** Text still being composed, to show underlined at the caret and never save. */
  preedit: string;
  /** The part of `preedit` to show as selected, or where its caret is when both are the same. */
  marked: [start: number, end: number] | null;
}

let owner: object | null = null;
let receive: ((composition: Composition) => void) | undefined;
let select: ((anchor: number, caret: number) => void) | undefined;

adler.composed = (before, after, commit, preedit, start, end) =>
  receive?.({ before, after, commit, preedit, marked: start === undefined ? null : [start, end!] });

adler.selectField = (anchor, caret) => select?.(anchor, caret);

/**
 * Lets input methods type into a field for as long as it has the keyboard. Their window follows `caret`.
 * Screen readers read the text then too, if `caret` is in something with the role `textbox`, and select in it with `onSelect`.
 */
export function textInput(
  caret: AdlerNode,
  edited: () => EditedText,
  onCompose: (composition: Composition) => void,
  onSelect?: (anchor: number, caret: number) => void,
): void {
  const self = {};
  owner = self;
  receive = onCompose;
  select = onSelect;
  createEffect(() => {
    const { text, caret: at, anchor, secret = false } = edited();
    if (owner === self) adler.editText(caret.id, secret ? "" : text, secret ? 0 : at, secret ? 0 : anchor, secret);
  });
  onCleanup(() => {
    if (owner !== self) return;
    owner = null;
    receive = undefined;
    select = undefined;
    adler.editText(0);
  });
}
