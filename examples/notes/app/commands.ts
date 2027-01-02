// Written by Adler from the app's Rust code.

import { command, topicFromSetup } from "@lantharos/adler";

/** Puts a note at the top. */
export const add = (text: string) => command<Note>("add", { text });

export const remove = (id: number) => command<void>("remove", { id });

/** Makes a note of each file, and says how many there are so far. */
export const takeIn = (files: string[], progress: (value: number) => void) => command<void>("take_in", { files, progress });

/** Every note, newest first. */
export const notes = topicFromSetup<Note[]>("notes");

/**  Something worth keeping. */
export type Note = {
  id: number,
  text: string,
};
