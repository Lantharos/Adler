import { createSignal } from "./signals.ts";

export interface InputMode {
  touch: boolean;
  tablet: boolean;
  keyboard: boolean;
}

const [mode, setMode] = createSignal<InputMode>({ touch: false, tablet: false, keyboard: false });

adler.inputModeEvent = (touch, tablet, keyboard) => setMode({ touch, tablet, keyboard });

export const inputMode = mode;
