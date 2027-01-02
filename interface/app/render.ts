import { host } from "../core/host.ts";
import { createEffect, createRoot, untrack } from "../core/signals.ts";
import { readTopic } from "../core/topics.ts";
import { nodes } from "../nodes/children.ts";
import type { Child } from "../nodes/props.ts";

/** An app's messages in one language. */
export interface Messages {
  /** The language they are in, such as `de` or `pt-BR`. */
  language: string;
  /** The language for dates and numbers, which can be another one. */
  formats: string;
  /** Fluent source: English, then the language's own messages, which take the place of the English ones. */
  source: string;
}

/** What a message can have put into it. */
export type MessageValue = string | number | Date;

/** The app's messages by id, with what each one takes. The app's `commands.ts` fills it in. */
export interface AppMessages {}

/** The messages of the language in use. The interface is drawn again when it changes. */
export const messages = readTopic<Messages>("adler.messages");

const shown: { draw: () => Child; clear: () => void }[] = [];

/** Shows an interface in the window. */
export function render(app: () => Child): void {
  shown.push({ draw: app, clear: mount(app) });
}

function mount(app: () => Child): () => void {
  return createRoot((dispose) => {
    const roots = nodes(app());
    roots.forEach(host.mount);
    return () => {
      dispose();
      roots.forEach(host.remove);
    };
  });
}

adler.clear = () => shown.forEach(({ clear }) => clear());

let language = untrack(messages);
createEffect(() => {
  const next = messages();
  if (next === language) return;
  language = next;
  untrack(() => {
    for (const drawn of shown) {
      drawn.clear();
      drawn.clear = mount(drawn.draw);
    }
  });
});
