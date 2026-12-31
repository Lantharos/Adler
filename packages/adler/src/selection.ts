import { host } from "./host.ts";
import type { AdlerNode } from "./jsx-runtime.ts";
import { createSignal } from "./signals.ts";

const [selected, setSelected] = createSignal("");
adler.selected = setSelected;

/** The text selected in this window, empty when there is none. */
export const selectedText = selected;

/** Selects all the text in a `selectable` view. */
export function selectAll(node: AdlerNode): void {
  host.selectAll(node.id);
}
