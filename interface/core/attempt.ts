type ErrorListener = (error: Error) => void;

const listeners = new Set<ErrorListener>();
let telling = false;

/** What a command of the program answered instead of a result. */
export class CommandError extends Error {
  override name = "CommandError";

  constructor(
    message: string,
    /** The command's name in Rust. */
    readonly command: string,
  ) {
    super(message);
  }
}

/** Calls `listener` with every error nothing in the app caught, which is the place to show them. Returns what stops it. */
export function onUnhandledError(listener: ErrorListener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function fail(thrown: unknown): void {
  const shown = listeners.size > 0 && !telling;
  if (!shown || !(thrown instanceof CommandError)) adler.failed(thrown);
  if (!shown) return;
  const error = asError(thrown);
  telling = true;
  notify(listeners, error);
  telling = false;
}

export function asError(thrown: unknown): Error {
  return thrown instanceof Error ? thrown : new Error(String(thrown));
}

adler.unhandled = fail;

export function attempt<T extends unknown[], R>(work: (...values: T) => R, ...values: T): R | undefined {
  try {
    return work(...values);
  } catch (error) {
    fail(error);
  }
}

export function notify<T extends unknown[]>(listeners: Set<(...values: T) => unknown>, ...values: T): boolean {
  let taken = false;
  for (const listener of [...listeners]) if (listeners.has(listener)) taken = attempt(listener, ...values) === true || taken;
  return taken;
}
