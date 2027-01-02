import { attempt, CommandError } from "../core/attempt.ts";
import { batch, onCleanup, type Accessor } from "../core/signals.ts";
import { happened, listen, readTopic, setTopic } from "../core/topics.ts";

const enum Delivery {
  Topic = 0,
  Event = 1,
  Message = 2,
  Closed = 3,
  Answer = 4,
  Refusal = 5,
}

interface Waiting {
  command: string;
  answer(value: unknown): void;
  refuse(error: CommandError): void;
}

const waiting = new Map<number, Waiting>();
const channels = new Map<number, (value: unknown) => void>();
let lastCall = adler.calls ?? 0;
let lastChannel = lastCall;

adler.deliver = (items) =>
  batch(() => {
    for (let index = 0; index < items.length; index += 3) {
      deliver(items[index] as Delivery, items[index + 1] as string & number, items[index + 2]);
    }
  });

function deliver(kind: Delivery, key: string & number, value: unknown) {
  if (kind === Delivery.Topic) return setTopic(key, value);
  if (kind === Delivery.Event) return happened(key, value);
  if (kind === Delivery.Closed) return void channels.delete(key);
  if (kind === Delivery.Message) {
    const receive = channels.get(key);
    if (receive) attempt(receive, value);
    return;
  }
  const call = waiting.get(key);
  if (!call) return;
  waiting.delete(key);
  if (kind === Delivery.Answer) call.answer(value);
  else call.refuse(new CommandError(String(value), call.command));
}

/** Calls one of the program's commands. Functions among the arguments hear what it sends through its channels. */
export function command<T>(name: string, values: Record<string, unknown> = {}): Promise<T> {
  const plain: Record<string, unknown> = {};
  const bytes: (string | Uint8Array)[] = [];
  for (const key in values) {
    const value = values[key];
    if (value instanceof Uint8Array) bytes.push(key, value);
    else if (typeof value === "function") channels.set((plain[key] = ++lastChannel), value as (value: unknown) => void);
    else plain[key] = value;
  }
  const id = ++lastCall;
  const { promise, resolve, reject } = Promise.withResolvers<T>();
  waiting.set(id, { command: name, answer: resolve as (value: unknown) => void, refuse: reject });
  adler.command(id, name, JSON.stringify(plain), bytes);
  return promise;
}

/** A value of the program's that the interface follows. It is undefined until the program first sends it. */
export function topic<T>(name: string): Accessor<T | undefined> {
  return readTopic<T>(name);
}

/** A topic that the program always sends before the interface starts. */
export function topicFromSetup<T>(name: string): Accessor<T> {
  return readTopic<T>(name) as Accessor<T>;
}

/** Something that happens in the program. Listening stops with the component that listens, or when the returned function is called. */
export function event<T>(name: string): (listener: (value: T) => void) => () => void {
  return (listener) => {
    const stop = listen(name, listener as (value: unknown) => void);
    onCleanup(stop);
    return stop;
  };
}
