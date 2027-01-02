import { after, createEffect, createSignal, createTask, For, keep, launch, notification, render, restored, type Child } from "@lantharos/adler";

import { add, look, notes, remove, saveAsText, takeIn, turnAround, type Note } from "./commands.ts";
import { Field } from "./field.tsx";
import { Scroll } from "./scroll.tsx";

const TEN_MINUTES = 10 * 60_000;

const [draft, setDraft] = createSignal(restored<string>() ?? "");
keep(draft);

function Notes() {
  const [taken, setTaken] = createSignal(0);
  const adding = createTask(add);
  const taking = createTask(takeIn);
  const saving = createTask(saveAsText);

  const write = async () => {
    if (await adding.run(draft())) setDraft("");
  };
  createEffect(() => {
    const { files } = launch();
    if (files.length > 0) void taking.run(files, setTaken);
  });

  return (
    <view class="flex flex-col gap-3 w-full h-full p-4 bg-paper text-ink text-[15px]">
      <Field value={draft} onInput={setDraft} onEnter={write} placeholder="Write a note" />
      {() => taking.busy() && <view class="px-3 text-quiet">Reading file {() => taken() + 1}…</view>}
      {() => {
        const error = adding.error() ?? taking.error() ?? saving.error();
        return error && <view class="px-3 text-wrong">{error.message}</view>;
      }}
      <Scroll>
        <For each={() => (look().oldestFirst ? notes().toReversed() : notes())} by={(note) => note.id}>
          {(note) => <Row note={note} />}
        </For>
      </Scroll>
      <view class="flex gap-4 px-3">
        <Action onClick={turnAround}>{() => (look().oldestFirst ? "Oldest first" : "Newest first")}</Action>
        <Action onClick={saving.run}>Save as text…</Action>
      </view>
    </view>
  );
}

function Row({ note }: { note: () => Note }) {
  const removing = createTask(() => remove(note().id));
  const remind = () => {
    const { text } = note();
    after(TEN_MINUTES, () => notification({ title: "You wanted to be reminded", body: text }));
  };

  return (
    <view class="group flex gap-3 shrink-0 px-3 py-2.5 rounded-lg hover:bg-hover">
      <view class="flex-1 min-w-0">{() => note().text}</view>
      <view class="flex gap-3 self-start opacity-0 group-hover:opacity-100">
        <Action onClick={remind}>In 10 minutes</Action>
        <Action onClick={removing.run}>Remove</Action>
      </view>
    </view>
  );
}

function Action({ onClick, children }: { onClick: () => void; children: Child }) {
  return (
    <view class="opacity-60 hover:opacity-100" accessibility={{ role: "button" }} onClick={onClick}>
      {children}
    </view>
  );
}

render(Notes);
