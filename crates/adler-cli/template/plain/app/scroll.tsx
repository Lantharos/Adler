import { createMemo, createSignal, type Child } from "@lantharos/adler";

/** As much of its content as there is room for, with the wheel moving through the rest. */
export function Scroll({ children }: { children: Child }) {
  const [room, setRoom] = createSignal(0);
  const [height, setHeight] = createSignal(0);
  const [wanted, setWanted] = createSignal(0);
  const offset = createMemo(() => Math.max(0, Math.min(wanted(), height() - room())));

  return (
    <view
      class="flex-1 flex-col min-h-0 overflow-hidden"
      smoothScroll
      onLayout={(_, height) => setRoom(height)}
      onScroll={(delta) => setWanted(offset() + delta)}
    >
      <view class="flex-col shrink-0" style={() => ({ y: -offset() })} onLayout={(_, height) => setHeight(height)}>
        {children}
      </view>
    </view>
  );
}
