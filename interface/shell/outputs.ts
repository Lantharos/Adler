import type { Output } from "../core/native.ts";
import { createSignal } from "../core/signals.ts";

const [outputList, setOutputs] = createSignal<Output[]>([]);
const [displaysAwake, setDisplaysAwake] = createSignal(true);

adler.outputs = setOutputs;
adler.displaysEvent = setDisplaysAwake;

export const outputs = outputList;
export const displaysOn = displaysAwake;
