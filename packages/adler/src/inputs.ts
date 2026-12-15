import { createSignal } from "./signals.ts";

export interface InputSources {
  layouts: string[];
  current: number;
}

export interface Modifiers {
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
}

const [sources, setSources] = createSignal<InputSources | null>(null);
const modifierListeners = new Set<(modifiers: Modifiers) => void>();

adler.inputSourcesEvent = (layouts, current) => setSources({ layouts, current });
adler.modifiersEvent = (shift, ctrl, alt, logo) =>
  modifierListeners.forEach((listener) => listener({ shift, ctrl, alt, logo }));

export const inputSources = sources;

export function activateInputSource(index: number): void {
  adler.activateInputSource(index);
}

export function listenModifiers(listener: (modifiers: Modifiers) => void): () => void {
  modifierListeners.add(listener);
  return () => modifierListeners.delete(listener);
}
