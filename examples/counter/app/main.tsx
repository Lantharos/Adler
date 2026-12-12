import { createMemo, createSignal, onKey, render } from "@lantharos/adler";

function Counter() {
  const [count, setCount] = createSignal(0);
  const parity = createMemo(() => (count() % 2 === 0 ? "Even" : "Odd"));
  onKey((key) => {
    if (key.key === "plus" || key.key === "equal") setCount((value) => value + 1);
    if (key.key === "minus") setCount((value) => value - 1);
  });

  return (
    <view class="flex flex-col gap-5 p-6 w-full h-full glass bg-surface/70 text-ink">
      <view class="text-3xl font-semibold">{() => count()}</view>
      <view class="text-sm text-quiet">{parity}</view>
      <view class="flex gap-3">
        <view
          class="px-5 py-2.5 rounded-xl bg-accent hover:bg-accent-lifted text-[15px] font-medium"
          onClick={() => setCount((value) => value + 1)}
        >
          Add one
        </view>
        <view
          class="px-5 py-2.5 rounded-xl border border-line bg-raised hover:bg-lifted active:bg-pressed font-medium"
          onClick={() => setCount(0)}
        >
          Reset
        </view>
      </view>
    </view>
  );
}

render(() => <Counter />);
