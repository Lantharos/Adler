export interface ShortcutHandlers {
  pressed?(): void;
  released?(): void;
  cancelled?(): void;
}

export interface ShortcutOptions {
  unmaskable?: boolean;
  lockScreen?: boolean;
}

type Phase = keyof ShortcutHandlers;

const handlers = new Map<number, ShortcutHandlers>();
let nextId = 1;

adler.shortcutEvent = (id, phase) => handlers.get(id)?.[phase as Phase]?.();

export function shortcut(accelerator: string, on: ShortcutHandlers, options: ShortcutOptions = {}): () => void {
  const id = nextId++;
  handlers.set(id, on);
  adler.shortcut(id, accelerator, options.unmaskable ?? false, options.lockScreen ?? false);
  return () => {
    handlers.delete(id);
    adler.unbindShortcut(id);
  };
}
