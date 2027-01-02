import { createSignal } from "../core/signals.ts";

export interface InputMode {
  touch: boolean;
  tablet: boolean;
  keyboard: boolean;
  pen: boolean;
}

const [mode, setMode] = createSignal<InputMode>({ touch: false, tablet: false, keyboard: false, pen: false });

adler.inputModeEvent = (touch, tablet, keyboard, pen) =>
  setMode((previous) =>
    previous.touch === touch && previous.tablet === tablet && previous.keyboard === keyboard && previous.pen === pen
      ? previous
      : { touch, tablet, keyboard, pen },
  );

export const inputMode = mode;
