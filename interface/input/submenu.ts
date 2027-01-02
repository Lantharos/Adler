import { createSignal, onCleanup } from "../core/signals.ts";
import { after } from "../core/timers.ts";

export function createSubmenu() {
  const [active, setActive] = createSignal<number | null>(null);
  let keyboard = false;
  let pending: number | null = null;
  let cancel: (() => void) | undefined;

  function clear() {
    cancel?.();
    cancel = undefined;
    pending = null;
  }

  function open(index: number | null, focusFirst = false) {
    clear();
    keyboard = focusFirst;
    setActive(index);
  }

  function hover(index: number, inside: boolean) {
    if (!inside) {
      if (pending === index) clear();
      return;
    }
    clear();
    if (active() === index) return;
    pending = index;
    cancel = after(120, () => open(index));
  }

  onCleanup(clear);
  return { active, hover, open, close: () => open(null), focusFirst: () => keyboard };
}
