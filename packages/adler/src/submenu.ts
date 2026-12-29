import { createSignal, onCleanup } from "./signals.ts";
import { after } from "./timers.ts";

export function createSubmenu() {
  const [visible, setVisible] = createSignal(false);
  let keyboard = false;
  let cancel: (() => void) | undefined;

  function show(next: boolean, focusFirst = false) {
    keyboard = focusFirst;
    cancel?.();
    cancel = undefined;
    setVisible(next);
  }

  function hover(inside: boolean) {
    cancel?.();
    cancel = undefined;
    if (inside !== visible()) cancel = after(inside ? 120 : 150, () => show(inside));
  }

  onCleanup(() => cancel?.());
  return {
    visible,
    hover,
    open: (focusFirst = false) => show(true, focusFirst),
    close: () => show(false),
    focusFirst: () => keyboard,
  };
}
