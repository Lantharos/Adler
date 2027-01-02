import { createEffect, createSignal, every, hide, onCleanup, onCloseRequest, render, windowShown, type Child } from "@lantharos/adler";

import { likeIt, ready, start, stop, taste } from "./commands.ts";

const minutesAndSeconds = (milliseconds: number) => {
  const seconds = Math.max(0, Math.ceil(milliseconds / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
};

function Kettle() {
  const [left, setLeft] = createSignal(0);

  createEffect(() => {
    const time = ready();
    if (time === null || !windowShown()) return;
    const count = () => setLeft(time - Date.now());
    count();
    onCleanup(every(1000, count));
  });
  onCloseRequest(hide);

  return (
    <view class="flex flex-col items-center justify-center gap-6 w-full h-full bg-table text-ink text-[15px]">
      <view class="text-[60px] font-semibold tabular-nums">{() => minutesAndSeconds(ready() === null ? taste().minutes * 60_000 : left())}</view>
      {() =>
        ready() === null ? (
          <view class="flex gap-2">
            <Round label="Less" onClick={() => likeIt(taste().minutes - 1)}>−</Round>
            <Main onClick={start}>Start</Main>
            <Round label="More" onClick={() => likeIt(taste().minutes + 1)}>+</Round>
          </view>
        ) : (
          <Main onClick={stop}>Take it out</Main>
        )
      }
    </view>
  );
}

function Main({ onClick, children }: { onClick: () => void; children: Child }) {
  return (
    <view class="flex items-center h-11 px-6 rounded-full bg-leaf hover:bg-leaf-lifted text-[#ffffff] font-medium" accessibility={{ role: "button" }} onClick={onClick}>
      {children}
    </view>
  );
}

function Round({ label, onClick, children }: { label: string; onClick: () => void; children: Child }) {
  return (
    <view class="flex items-center justify-center size-11 rounded-full bg-cup hover:bg-held text-lg" accessibility={{ role: "button", label }} onClick={onClick}>
      {children}
    </view>
  );
}

render(Kettle);
