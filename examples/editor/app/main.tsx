import { createDocument, createEffect, createSignal, createTask, focusNode, launch, render, type AdlerNode, type Child, type Key, type TextLook } from "@lantharos/adler";

import { open, page, save } from "./commands.ts";
import { Find } from "./find.tsx";

const LOOKS: Record<string, TextLook> = {
  comment: { color: { light: "#7b8190", dark: "#7d8594" }, italic: true },
  string: { color: { light: "#2e7d4f", dark: "#8fce9f" } },
  number: { color: { light: "#a1560f", dark: "#e5b37a" } },
  keyword: { color: { light: "#7a3fb8", dark: "#c6a0f6" } },
  call: { color: { light: "#1f62b5", dark: "#8ab8f5" } },
  type: { color: { light: "#0f7480", dark: "#7fd1d8" } },
};

function Editor() {
  const document = createDocument(page().document);
  const { state } = document;
  const [wrap, setWrap] = createSignal(false);
  const [spelling, setSpelling] = createSignal(false);
  const [finding, setFinding] = createSignal(false);
  const opening = createTask(open);
  const saving = createTask(save);

  createEffect(() => {
    const [file] = launch().files;
    if (file) void opening.run(file);
  });
  createEffect(() => document.checkSpelling(spelling() ? "en_US" : null));

  const onKey = ({ key, ctrl }: Key) => {
    if (ctrl && key === "s") void saving.run(page().file);
    else if (ctrl && key === "o") void opening.run(null);
    else if (ctrl && key === "f") setFinding(true);
    else if (key === "Escape" && finding()) setFinding(false);
    else return false;
    return true;
  };
  const name = () => page().file?.split("/").at(-1) ?? "New document";

  const text = (
    <textEditor
      class="flex-1 min-h-0 py-2.5 pr-6 pl-1.5 font-mono text-[14px] leading-[1.3]"
      accessibility={{ role: "textbox", label: "Text" }}
      document={document}
      wrap={wrap}
      lineNumbers
      folding
      currentLine
      marks
      roomBelow={0.3}
      placeholder="Write something"
      looks={LOOKS}
      onKey={onKey}
    />
  ) as AdlerNode;
  createEffect(() => finding() || focusNode(text));

  return (
    <view class="flex flex-col w-full h-full bg-page text-ink text-[14px]">
      <view class="flex items-center gap-1 shrink-0 h-12 px-2 bg-bar">
        <view class="flex-1 min-w-0 px-2 font-medium truncate">{() => (state().changed ? `${name()} •` : name())}</view>
        <Button onClick={() => setSpelling(!spelling())}>{() => (spelling() ? "Ignore spelling" : "Check spelling")}</Button>
        <Button onClick={() => setWrap(!wrap())}>{() => (wrap() ? "Long lines" : "Wrap lines")}</Button>
        <Button onClick={() => opening.run(null)}>Open…</Button>
        <Button onClick={() => saving.run(page().file)}>Save</Button>
      </view>
      {() => finding() && <Find document={document} onClose={() => setFinding(false)} />}
      {text}
      <view class="flex items-center gap-4 shrink-0 h-8 px-4 bg-bar text-quiet text-[12px] tabular-nums">
        <view>{() => `Line ${state().line}, column ${state().column}`}</view>
        {() => state().carets > 1 && <view>{() => `${state().carets} carets`}</view>}
        {() => state().selected > 0 && <view>{() => `${state().selected} selected`}</view>}
        {() => {
          const error = opening.error() ?? saving.error();
          return error && <view class="text-wrong">{error.message}</view>;
        }}
      </view>
    </view>
  );
}

function Button({ onClick, children }: { onClick: () => void; children: Child }) {
  return (
    <view class="flex items-center h-8 px-3 rounded-md hover:bg-held" accessibility={{ role: "button" }} onClick={onClick}>
      {children}
    </view>
  );
}

render(Editor);
