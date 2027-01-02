import { createEffect, createSignal, createTask, For, keep, launch, render, restored } from "@lantharos/adler";

import { add, notes, remove, takeIn, type Note } from "./commands.ts";
import { Field } from "./field.tsx";
import { Scroll } from "./scroll.tsx";

const [draft, setDraft] = createSignal(restored<string>() ?? "");
keep(draft);

function Notes() {
  const [taken, setTaken] = createSignal(0);
  const adding = createTask(add);
  const taking = createTask(takeIn);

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
        const error = adding.error() ?? taking.error();
        return error && <view class="px-3 text-wrong">{error.message}</view>;
      }}
      <Scroll>
        <For each={notes} by={(note) => note.id}>
          {(note) => <Row note={note} />}
        </For>
      </Scroll>
    </view>
  );
}

function Row({ note }: { note: () => Note }) {
  const removing = createTask(() => remove(note().id));

  return (
    <view class="group flex gap-3 shrink-0 px-3 py-2.5 rounded-lg hover:bg-hover">
      <view class="flex-1 min-w-0">{() => note().text}</view>
      <view
        class="self-start text-quiet opacity-0 group-hover:opacity-100"
        accessibility={{ role: "button", label: "Remove" }}
        onClick={removing.run}
      >
        Remove
      </view>
    </view>
  );
}

render(Notes);
