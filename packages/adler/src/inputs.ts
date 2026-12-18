import { createSignal } from "./signals.ts";

export interface InputSource {
  type: "xkb" | "ibus";
  id: string;
  name?: string;
  symbol?: string;
  language?: string;
}

export interface InputProperty {
  kind: "normal" | "toggle" | "radio" | "menu" | "separator";
  key: string;
  label: string;
  symbol: string;
  checked: boolean;
  sensitive: boolean;
  children: InputProperty[];
}

export type ListedProperty = Omit<InputProperty, "children"> & { depth: number };

export interface InputSources {
  sources: InputSource[];
  current: number;
  properties: InputProperty[];
}

export interface Modifiers {
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
}

const [sources, setSources] = createSignal<InputSources | null>(null);
const modifierListeners = new Set<(modifiers: Modifiers) => void>();

adler.inputSourcesEvent = (sources, current, listed) =>
  setSources({ sources, current, properties: nested(listed) });
adler.modifiersEvent = (shift, ctrl, alt, logo) => {
  const value = { shift, ctrl, alt, logo };
  for (const listener of [...modifierListeners]) if (modifierListeners.has(listener)) listener(value);
};

export const inputSources = sources;

export function activateInputSource(index: number): void {
  adler.activateInputSource(index);
}

export function activateInputProperty(key: string, checked: boolean): void {
  adler.activateInputProperty(key, checked);
}

function nested(listed: ListedProperty[]): InputProperty[] {
  const roots: InputProperty[] = [];
  const parents: InputProperty[][] = [roots];
  for (const { depth, ...item } of listed) {
    const clamped = Math.min(Math.max(0, depth), parents.length - 1);
    const property: InputProperty = { ...item, children: [] };
    parents[clamped]!.push(property);
    parents[clamped + 1] = property.children;
  }
  return roots;
}

export function listenModifiers(listener: (modifiers: Modifiers) => void): () => void {
  modifierListeners.add(listener);
  return () => modifierListeners.delete(listener);
}
