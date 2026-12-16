type Subscribers = Set<Computation>;

type Context = ReadonlyMap<symbol, unknown>;

interface Computation {
  run: () => void;
  context: Context;
  sources: Subscribers[];
  cleanups: (() => void)[];
  children: Computation[];
  destroyed: boolean;
}

let observer: Computation | null = null;
let context: Context = new Map();
let tracking = false;
let batching = 0;
const queued = new Set<Computation>();

export type Accessor<T> = () => T;
export type Setter<T> = (next: T | ((previous: T) => T)) => void;

export function createSignal<T>(initial: T): [Accessor<T>, Setter<T>] {
  let value = initial;
  const subscribers: Subscribers = new Set();
  const read = () => {
    if (observer && tracking) {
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
      if (computation.destroyed) return;
      dispose(computation);
      const parent = observer;
      const parentTracking = tracking;
      const parentContext = context;
      observer = computation;
      tracking = true;
      context = computation.context;
      try {
        effect();
      } finally {
        observer = parent;
        tracking = parentTracking;
        context = parentContext;
      }
    },
    context,
    sources: [],
    cleanups: [],
    children: [],
    destroyed: false,
  };
  observer?.children.push(computation);
  computation.run();
}

export function createRoot<T>(work: (dispose: () => void) => T): T {
  const root: Computation = { run: () => {}, context, sources: [], cleanups: [], children: [], destroyed: false };
  const parent = observer;
  const parentTracking = tracking;
  observer = root;
  tracking = false;
  try {
    return work(() => destroy(root));
  } finally {
    observer = parent;
    tracking = parentTracking;
  }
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
  const parentTracking = tracking;
  tracking = false;
  try {
    return read();
  } finally {
    tracking = parentTracking;
  }
}

export interface Provided<T> {
  use(): T;
  provide<R>(value: T, work: () => R): R;
}

export function createContext<T>(fallback: T): Provided<T> {
  const key = Symbol();
  return {
    use: () => (context.has(key) ? (context.get(key) as T) : fallback),
    provide(value, work) {
      const parent = context;
      context = new Map(parent).set(key, value);
      try {
        return work();
      } finally {
        context = parent;
      }
    },
  };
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
  computation.children.forEach(destroy);
  computation.children = [];
  computation.cleanups.splice(0).forEach((cleanup) => cleanup());
}

function destroy(computation: Computation) {
  computation.destroyed = true;
  queued.delete(computation);
  dispose(computation);
}
