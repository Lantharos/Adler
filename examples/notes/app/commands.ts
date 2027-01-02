// Written by Adler from the app's Rust code.

import { command, topicFromSetup } from "@lantharos/adler";

/** Puts a note at the top. */
export const add = (text: string) => command<Note>("add", { text });

export const remove = (id: number) => command<void>("remove", { id });

/** Makes a note of each file, and says how many there are so far. */
export const takeIn = (files: string[], progress: (value: number) => void) => command<void>("take_in", { files, progress });

export const turnAround = () => command<void>("turn_around");

/** Writes every note to a file, unless the person decides against it. */
export const saveAsText = () => command<void>("save_as_text");

/** Every note, newest first. */
export const notes = topicFromSetup<Note[]>("notes");

/** How the list looks, also the next time the app opens. */
export const look = topicFromSetup<Look>("look");

export type Look = {
  oldestFirst: boolean,
};

/** Something worth keeping. */
export type Note = {
  id: number,
  text: string,
};
