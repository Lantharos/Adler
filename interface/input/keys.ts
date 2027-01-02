import { notify } from "../core/attempt.ts";
import { host } from "../core/host.ts";
import type { Key } from "../core/native.ts";
import { createSignal, onCleanup } from "../core/signals.ts";

export interface LockKeys {
  capsLock: boolean;
  numLock: boolean;
}

export interface Modifiers {
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
}

const [locks, setLocks] = createSignal<LockKeys | undefined>(undefined);
const modifierListeners = new Set<(modifiers: Modifiers) => void>();

adler.lockKeys = (capsLock, numLock) =>
  setLocks((previous) => (previous?.capsLock === capsLock && previous?.numLock === numLock ? previous : { capsLock, numLock }));
adler.modifiersEvent = (shift, ctrl, alt, logo) => notify(modifierListeners, { shift, ctrl, alt, logo });

export const lockKeys = locks;

/** Return `true` from the listener to keep Tab from moving the focus. */
export function onKey(listener: (key: Key) => boolean | void): void {
  onCleanup(host.onKey(listener));
}

export function onKeyRelease(listener: (key: Key) => void): void {
  onCleanup(host.onKeyRelease(listener));
}

export function onModifiers(listener: (modifiers: Modifiers) => void): void {
  modifierListeners.add(listener);
  onCleanup(() => modifierListeners.delete(listener));
}

export function onScroll(listener: (delta: number, sideways: number) => void): void {
  onCleanup(host.onScroll(listener));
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
