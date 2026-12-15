import { createSignal } from "./signals.ts";

export interface ShortcutHandlers {
  pressed?(output?: string): void;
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

type Phase = keyof ShortcutHandlers;

const handlers = new Map<number, ShortcutHandlers>();
const [locks, setLocks] = createSignal<LockKeys | undefined>(undefined);
let nextId = 1;

adler.shortcutEvent = (id, phase, output) => handlers.get(id)?.[phase as Phase]?.(output);
adler.lockKeys = (capsLock, numLock) => setLocks({ capsLock, numLock });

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
