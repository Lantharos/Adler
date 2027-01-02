// Written by Adler from the app's Rust code.

import { command, topicFromSetup } from "@lantharos/adler";

export const add = (title: string) => command<void>("add", { title });

export const setDone = (id: number, done: boolean) => command<void>("set_done", { id, done });

export const clearDone = () => command<void>("clear_done");

/** Every task, the newest first. */
export const tasks = topicFromSetup<Task[]>("tasks");

declare module "@lantharos/adler" {
  interface AppMessages {
    "app-name": {};
    "clear-done": {};
    "new-task": {};
    "nothing-left": {};
  }
}

export type Task = {
  id: number,
  title: string,
  done: boolean,
};
