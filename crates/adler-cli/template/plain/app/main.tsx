import { createEffect, createSignal, createTask, For, launch, render, requestClose, windowAction } from "@lantharos/adler";
import { add, clearDone, setDone, tasks, type Task } from "./commands.ts";
import { Field } from "./field.tsx";
import { Scroll } from "./scroll.tsx";

function Main() {
  const [title, setTitle] = createSignal("");
  createEffect(() => setTitle(launch().arguments.join(" ")));

  const adding = createTask(async () => {
    const wanted = title().trim();
    if (!wanted) return;
    await add(wanted);
    setTitle("");
  });
  const clearing = createTask(clearDone);
  const anyDone = () => tasks().some((task) => task.done);

  return (
    <view class="flex-col gap-3 w-full h-full p-4 bg-page text-ink text-[15px]">
      <view class="absolute inset-0" onDrag={{ move: () => windowAction("move") }} />
      <view class="items-center gap-2 shrink-0">
        <Field value={title} onInput={setTitle} onEnter={adding.run} placeholder="New task" />
        <view
          class="size-11 shrink-0 items-center justify-center rounded-lg text-quiet hover:bg-hover"
          accessibility={{ role: "button", label: "Close" }}
          onClick={requestClose}
        >
          ✕
        </view>
      </view>
      <Scroll>
        <For each={tasks} by={(task) => task.id}>
          {(task) => <Row task={task} />}
        </For>
      </Scroll>
      {() =>
        anyDone() && (
          <view class="self-center px-4 py-2 rounded-full bg-field hover:bg-hover" accessibility={{ role: "button" }} onClick={clearing.run}>
            Clear done tasks
          </view>
        )
      }
    </view>
  );
}

function Row({ task }: { task: () => Task }) {
  return (
    <view
      class="items-center gap-3 shrink-0 px-3 py-2.5 rounded-lg hover:bg-hover"
      accessibility={() => ({ role: "checkbox", label: task().title, checked: task().done })}
      onClick={() => setDone(task().id, !task().done)}
    >
      {() => (task().done ? <view class="size-4 shrink-0 rounded-full bg-done" /> : <view class="size-4 shrink-0 rounded-full border border-quiet" />)}
      {() => (task().done ? <view class="min-w-0 text-quiet">{task().title}</view> : <view class="min-w-0">{task().title}</view>)}
    </view>
  );
}

render(Main);
