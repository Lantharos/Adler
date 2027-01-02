import type { Accessor } from "../core/signals.ts";
import { readTopic } from "../core/topics.ts";

/** What a `Feed` of the program sent last. */
export function feed<T>(name: string): Accessor<T | undefined> {
  return readTopic<T>(name);
}

/** Hands a value to the program's feeds. */
export function post(name: string, value: unknown): void {
  adler.post(name, JSON.stringify(value));
}
