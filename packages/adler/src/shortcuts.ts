import type { Key } from "./host.ts";
import { createSignal, onCleanup } from "./signals.ts";

export interface ShortcutHandlers {
  pressed?(output: string | undefined, consumeHeldModifiers: () => void): void;
  released?(): void;
  cancelled?(): void;
}

export interface ShortcutOptions {
  unmaskable?: boolean;
  lockScreen?: boolean;
  repeats?: boolean;
}

export interface LockKeys {
  capsLock: boolean;
  numLock: boolean;
}

const handlers = new Map<number, ShortcutHandlers>();
const [locks, setLocks] = createSignal<LockKeys | undefined>(undefined);
let nextId = 1;

adler.shortcutEvent = (id, phase, output, serial) => {
  const on = handlers.get(id);
  if (phase === "pressed") on?.pressed?.(output, () => adler.consumeHeld(id, serial));
  else on?.[phase]?.();
};
adler.lockKeys = (capsLock, numLock) =>
  setLocks((previous) => (previous?.capsLock === capsLock && previous?.numLock === numLock ? previous : { capsLock, numLock }));

export const lockKeys = locks;

export function shortcut(accelerator: string, on: ShortcutHandlers, options: ShortcutOptions = {}): () => void {
  const id = nextId++;
  handlers.set(id, on);
  adler.shortcut(id, accelerator, options.unmaskable ?? false, options.lockScreen ?? false, options.repeats ?? false);
  return () => {
    handlers.delete(id);
    adler.unbindShortcut(id);
  };
}

let recording = 0;

/** Lets the window receive keys the desktop uses itself, such as Super, until whatever called it goes away. */
export function inhibitShortcuts(): void {
  if (!recording++) adler.inhibitShortcuts(true);
  onCleanup(() => {
    if (!--recording) adler.inhibitShortcuts(false);
  });
}

const LETTERS = new Map([[16, "qwertyuiop"], [30, "asdfghjkl"], [44, "zxcvbnm"]].flatMap(([first, row]) => [...(row as string)].map((letter, at) => [(first as number) + at, letter] as const)));

/** The key a shortcut means, which is a Latin letter even while the keyboard writes another alphabet. */
export function shortcutKey({ key, code, base }: Key): string {
  if (base && base > "\x7f") return LETTERS.get(code) ?? key;
  return key.length === 1 ? key.toLowerCase() : key;
}
