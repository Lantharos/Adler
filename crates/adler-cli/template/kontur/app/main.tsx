import { createEffect, createSignal, createTask, For, launch, render } from "@lantharos/adler";
import { Checkbox, Empty, Page, Shell, t, TextField, ToolbarButton } from "@lantharos/kontur";
import { add, clearDone, setDone, tasks } from "./commands.ts";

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
    <Shell
      title={t("app-name")}
      actions={<ToolbarButton icon="trash-2" label={t("clear-done")} disabled={() => !anyDone()} onClick={clearing.run} />}
    >
      <view class="shrink-0 px-5 pb-2">
        <TextField label={t("new-task")} placeholder={t("new-task")} value={title} onChange={setTitle} onSubmit={adding.run} autoFocus />
      </view>
      <Page>
        {() =>
          tasks().length === 0 ? (
            <Empty icon="circle-check" title={t("nothing-left")} />
          ) : (
            <For each={tasks} by={(task) => task.id}>
              {(task) => (
                <view class="flex-col py-0.5" style={() => ({ opacity: task().done ? 0.5 : 1 })}>
                  <Checkbox label={task().title} checked={() => task().done} onChange={(done) => setDone(task().id, done)} />
                </view>
              )}
            </For>
          )
        }
      </Page>
    </Shell>
  );
}

render(Main);
