import { createDocument, createEffect, focusNode, onCleanup, type AdlerNode, type Key, type TextDocument } from "@lantharos/adler";

interface FindProps {
  document: TextDocument;
  onClose: () => void;
}

/** Looks for what is typed into it. */
export function Find({ document, onClose }: FindProps) {
  const wanted = createDocument(document.selectedText());
  const { state } = document;
  wanted.run("selectAll");

  createEffect(() => {
    wanted.state();
    document.find(wanted.text(), { select: true });
  });
  onCleanup(() => document.find(""));

  const onKey = ({ key, shift }: Key) => {
    if (key === "Escape") onClose();
    else if (key === "Return") shift ? document.findPrevious() : document.findNext();
    else return false;
    return true;
  };
  const field = (
    <textEditor
      class="flex-1 h-8 px-3 py-1.5 rounded-md bg-page"
      accessibility={{ role: "textbox", label: "Find" }}
      document={wanted}
      placeholder="Find"
      onKey={onKey}
    />
  ) as AdlerNode;
  createEffect(() => focusNode(field));

  return (
    <view class="flex items-center gap-3 shrink-0 h-12 px-2 bg-bar">
      {field}
      <view class="w-24 text-quiet tabular-nums">{() => (wanted.state().length > 0 ? `${state().currentMatch} of ${state().matches}` : "")}</view>
    </view>
  );
}
