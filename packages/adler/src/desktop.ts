import type { Toplevel, ToplevelAction } from "./host.ts";
import { createSignal } from "./signals.ts";

const [list, setList] = createSignal<Toplevel[]>([]);
adler.toplevels = setList;

export const toplevels = list;

export function controlToplevel(id: number, action: ToplevelAction): void {
  adler.toplevel(id, action);
}
