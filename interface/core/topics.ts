import { notify } from "./attempt.ts";
import { createSignal, type Accessor, type Setter } from "./signals.ts";

const topics = new Map<string, [Accessor<unknown>, Setter<unknown>]>();
const listeners = new Map<string, Set<(value: unknown) => void>>();

adler.emit = setTopic;

function held(name: string): [Accessor<unknown>, Setter<unknown>] {
  let found = topics.get(name);
  if (!found) topics.set(name, (found = createSignal<unknown>(adler.feeds[name])));
  return found;
}

export function setTopic(name: string, value: unknown): void {
  held(name)[1](() => value);
}

/** The last value the program sent under a name, or undefined before the first. */
export function readTopic<T>(name: string): Accessor<T | undefined> {
  return held(name)[0] as Accessor<T | undefined>;
}

export function happened(name: string, value: unknown): void {
  const heard = listeners.get(name);
  if (heard) notify(heard, value);
}

export function listen(name: string, listener: (value: unknown) => void): () => void {
  let heard = listeners.get(name);
  if (!heard) listeners.set(name, (heard = new Set()));
  heard.add(listener);
  return () => heard.delete(listener);
}
