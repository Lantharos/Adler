import { createSignal, render } from "@lantharos/adler";

function Counter() {
  const [count, setCount] = createSignal(0);

  return (
    <view class="flex flex-col justify-center gap-6 w-full h-full p-8 bg-surface text-ink">
      <view class="text-4xl font-semibold">{count}</view>
      <view class="flex gap-3">
        <view
          class="px-5 py-2.5 rounded-xl bg-accent hover:bg-accent-lifted text-[#ffffff] font-medium"
          accessibility={{ role: "button" }}
          onClick={() => setCount((value) => value + 1)}
        >
          Add one
        </view>
        <view
          class="px-5 py-2.5 rounded-xl bg-raised hover:bg-lifted active:bg-pressed font-medium"
          accessibility={{ role: "button" }}
          onClick={() => setCount(0)}
        >
          Reset
        </view>
      </view>
    </view>
  );
}

render(Counter);
