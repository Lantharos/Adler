type Subscribers = Set<Computation>;

interface Computation {
  run: () => void;
  sources: Subscribers[];
  cleanups: (() => void)[];
  children: Computation[];
}

let observer: Computation | null = null;
let batching = 0;
const queued = new Set<Computation>();

export type Accessor<T> = () => T;
export type Setter<T> = (next: T | ((previous: T) => T)) => void;

export function createSignal<T>(initial: T): [Accessor<T>, Setter<T>] {
  let value = initial;
  const subscribers: Subscribers = new Set();
  const read = () => {
    if (observer) {
      subscribers.add(observer);
      observer.sources.push(subscribers);
    }
    return value;
  };
  const write: Setter<T> = (next) => {
    const resolved = typeof next === "function" ? (next as (previous: T) => T)(value) : next;
    if (Object.is(resolved, value)) return;
    value = resolved;
    batch(() => subscribers.forEach((computation) => queued.add(computation)));
  };
  return [read, write];
}

export function createEffect(effect: () => void): void {
  const computation: Computation = {
    run: () => {
      dispose(computation);
      const parent = observer;
      observer = computation;
      try {
        effect();
      } finally {
        observer = parent;
      }
    },
    sources: [],
    cleanups: [],
    children: [],
  };
  observer?.children.push(computation);
  computation.run();
}

export function createMemo<T>(compute: () => T): Accessor<T> {
  const [value, setValue] = createSignal<T>(undefined as T);
  createEffect(() => setValue(() => compute()));
  return value;
}

export function batch<T>(work: () => T): T {
  batching++;
  try {
    return work();
  } finally {
    if (--batching === 0) flushQueued();
  }
}

export function untrack<T>(read: () => T): T {
  const parent = observer;
  observer = null;
  try {
    return read();
  } finally {
    observer = parent;
  }
}

export function onCleanup(cleanup: () => void): void {
  observer?.cleanups.push(cleanup);
}

function flushQueued() {
  while (queued.size > 0) {
    const next = [...queued];
    queued.clear();
    batching++;
    next.forEach((computation) => computation.run());
    batching--;
  }
}

function dispose(computation: Computation) {
  computation.sources.forEach((subscribers) => subscribers.delete(computation));
  computation.sources = [];
  computation.children.forEach(dispose);
  computation.children = [];
  computation.cleanups.splice(0).forEach((cleanup) => cleanup());
}
