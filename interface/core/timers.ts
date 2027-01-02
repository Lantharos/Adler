import { attempt } from "./attempt.ts";

const callbacks = new Map<number, () => void>();

adler.fire = (timers) => {
  for (const id of timers) {
    const callback = callbacks.get(id);
    callbacks.delete(id);
    if (callback) attempt(callback);
  }
};

export function after(milliseconds: number, callback: () => void): () => void {
  const id = adler.timer(milliseconds);
  callbacks.set(id, callback);
  return () => {
    callbacks.delete(id);
    adler.cancelTimer(id);
  };
}

export function every(milliseconds: number, callback: () => void): () => void {
  let cancel = after(milliseconds, function tick() {
    cancel = after(milliseconds, tick);
    callback();
  });
  return () => cancel();
}

/** Makes dates follow the computer's new time zone. */
export function timeZoneChanged(): void {
  adler.timeZoneChanged();
}
