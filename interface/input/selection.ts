import { host } from "../core/host.ts";
import type { AdlerNode } from "../nodes/props.ts";
import { createSignal } from "../core/signals.ts";

const [selected, setSelected] = createSignal("");
adler.selected = setSelected;

/** The text selected in this window, empty when there is none. */
export const selectedText = selected;

/** Selects all the text in a `selectable` view. */
export function selectAll(node: AdlerNode): void {
  host.selectAll(node.id);
}
