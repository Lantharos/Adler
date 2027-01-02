import { createEffect, createSignal, focusNode, textInput, type AdlerNode, type Composition, type Key } from "@lantharos/adler";

interface FieldProps {
  value: () => string;
  onInput: (value: string) => void;
  onEnter: () => void;
  placeholder: string;
}

/** A line of text that is typed at its end. */
export function Field({ value, onInput, onEnter, placeholder }: FieldProps) {
  const [composing, setComposing] = createSignal("");
  const empty = () => value() === "" && composing() === "";

  const onKey = ({ key, text, ctrl, alt }: Key) => {
    if (key === "Return") onEnter();
    else if (key === "BackSpace") onInput([...value()].slice(0, -1).join(""));
    else if (text && !ctrl && !alt && text >= " ") onInput(value() + text);
    else return false;
    return true;
  };
  const onCompose = ({ before, commit, preedit }: Composition) => {
    onInput(value().slice(0, value().length - before) + commit);
    setComposing(preedit);
  };

  const caret = (<view class="w-px h-5 bg-ink" />) as AdlerNode;
  const field = (
    <view class="flex items-center h-11 px-3 rounded-lg bg-field" accessibility={{ role: "textbox", label: placeholder }} focusRing={false} typing onFocusKey={onKey}>
      <view>{() => value() + composing()}</view>
      {caret}
      {() => empty() && <view class="text-quiet">{placeholder}</view>}
    </view>
  ) as AdlerNode;

  textInput(caret, () => ({ text: value(), caret: value().length, anchor: value().length }), onCompose);
  createEffect(() => focusNode(field));
  return field;
}
