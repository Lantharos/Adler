// Written by Adler from the app's Rust code.

import { command, topicFromSetup } from "@lantharos/adler";

/** Opens a file, or lets the person choose one. */
export const open = (file?: string | null) => command<void>("open", { file });

/** Writes the document to its file, or to one the person chooses if it has none yet. */
export const save = (file?: string | null) => command<void>("save", { file });

/** What is open. */
export const page = topicFromSetup<Page>("page");

export type Page = {
  document: number,
  /** The file it is from, once there is one. */
  file: string | null,
};
