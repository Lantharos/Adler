import { batch, createEffect, createSignal } from "../core/signals.ts";
import { readTopic } from "../core/topics.ts";
import { setHighContrast, setScheme, type Scheme } from "../nodes/scheme.ts";
import { setTextScale } from "../nodes/text.ts";

interface Look {
  scheme: Scheme;
  contrast: boolean;
  textScale: number;
}

const system = readTopic<Look>("adler.look");

createEffect(() => {
  const look = system();
  if (!look) return;
  batch(() => {
    setScheme(look.scheme);
    setHighContrast(look.contrast);
    setTextScale(look.textScale);
  });
});

const [moving, setMoving] = createSignal<"full" | "reduced" | "off">("full");
adler.motionEvent = setMoving;

/** How much the person wants things to move. Adler's own animations follow it already. */
export const motion = moving;
