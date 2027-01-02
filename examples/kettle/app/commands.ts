// Written by Adler from the app's Rust code.

import { command, topicFromSetup } from "@lantharos/adler";

/** Puts the tea in, for as long as the person likes it. */
export const start = () => command<void>("start");

/** Takes it out early. */
export const stop = () => command<void>("stop");

export const likeIt = (minutes: number) => command<void>("like_it", { minutes });

/** When the tea is ready, in milliseconds since 1970, while there is some. */
export const ready = topicFromSetup<number | null>("ready");

/** How the person likes it. */
export const taste = topicFromSetup<Taste>("taste");

export type Taste = {
  minutes: number,
};
