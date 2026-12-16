import { createSignal } from "./signals.ts";

export interface InputMode {
  touch: boolean;
  tablet: boolean;
  keyboard: boolean;
  pen: boolean;
}

const [mode, setMode] = createSignal<InputMode>({ touch: false, tablet: false, keyboard: false, pen: false });

adler.inputModeEvent = (touch, tablet, keyboard, pen) => setMode({ touch, tablet, keyboard, pen });

export const inputMode = mode;
