import { attempt } from "./attempt.ts";

type Subscribers = Set<Computation>;

type Context = ReadonlyMap<symbol, unknown>;

interface Computation {
  order: number;
  run: () => void;
  owner: Computation | null;
  context: Context;
  sources: Subscribers[];
  cleanups: (() => void)[];
  children: Computation[];
  destroyed: boolean;
  queued: boolean;
  memo: boolean;
}

/** Computations waiting to run, what was made first before what reads it. */
class Queue {
  private waiting: Computation[] = [];
  private sorted = true;

  add(computation: Computation) {
    if (computation.queued) return;
    computation.queued = true;
    const next = this.waiting.at(-1);
    this.sorted &&= !next || next.order > computation.order;
    this.waiting.push(computation);
  }

  runNext(): boolean {
    if (!this.sorted) {
      this.waiting.sort((a, b) => b.order - a.order);
      this.sorted = true;
    }
    const next = this.waiting.pop();
    if (next?.queued && !replaced(next)) attempt(next.run);
    return next !== undefined;
  }
}

/** Whether an owner is about to run again, which makes what it owns anew. */
function replaced({ owner }: Computation): boolean {
  return owner !== null && (owner.queued || replaced(owner));
}

let observer: Computation | null = null;
let context: Context = new Map();
let tracking = false;
let batching = 0;
let created = 0;
const memos = new Queue();
const effects = new Queue();

export type Accessor<T> = () => T;
export type Setter<T> = (next: T | ((previous: T) => T)) => void;

function schedule(computation: Computation) {
  (computation.memo ? memos : effects).add(computation);
}

function follow(subscribers: Subscribers) {
  if (!observer || !tracking || subscribers.has(observer)) return;
  subscribers.add(observer);
  observer.sources.push(subscribers);
}

export function createSignal<T>(initial: T): [Accessor<T>, Setter<T>] {
  let value = initial;
  const subscribers: Subscribers = new Set();
  const read = () => {
    follow(subscribers);
    return value;
  };
  const write: Setter<T> = (next) => {
    const resolved = typeof next === "function" ? (next as (previous: T) => T)(value) : next;
    if (Object.is(resolved, value)) return;
    value = resolved;
    batch(() => subscribers.forEach(schedule));
  };
  return [read, write];
}

export function createStore<T extends object>(values: T): [T, (changes: Partial<T>) => void] {
  const fields = new Map<PropertyKey, Subscribers>();
  const store = new Proxy(values, {
    get(_, field) {
      if (observer && tracking) {
        let subscribers = fields.get(field);
        if (!subscribers) fields.set(field, (subscribers = new Set()));
        follow(subscribers);
      }
      return values[field as keyof T];
    },
  });
  const update = (changes: Partial<T>) =>
    batch(() => {
      for (const field in changes) {
        if (Object.is(values[field], changes[field])) continue;
        values[field] = changes[field]!;
        fields.get(field)?.forEach(schedule);
      }
    });
  return [store, update];
}

export function createEffect(effect: () => void): void {
  const computation: Computation = {
    order: created++,
    run: () => {
      computation.queued = false;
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
    owner: observer,
    context,
    sources: [],
    cleanups: [],
    children: [],
    destroyed: false,
    queued: false,
    memo: false,
  };
  observer?.children.push(computation);
  computation.run();
}

export function createRoot<T>(work: (dispose: () => void) => T): T {
  const root: Computation = {
    order: created++,
    run: () => {},
    owner: null,
    context,
    sources: [],
    cleanups: [],
    children: [],
    destroyed: false,
    queued: false,
    memo: false,
  };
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
  let value: T = undefined as T;
  let initialized = false;
  const subscribers: Subscribers = new Set();
  const computation: Computation = {
    order: created++,
    run: () => {
      computation.queued = false;
      if (computation.destroyed) return;
      dispose(computation);
      const parent = observer;
      const parentTracking = tracking;
      const parentContext = context;
      observer = computation;
      tracking = true;
      context = computation.context;
      let next: T;
      try {
        next = compute();
      } finally {
        observer = parent;
        tracking = parentTracking;
        context = parentContext;
      }
      if (!initialized || !Object.is(next, value)) {
        const notify = initialized;
        value = next;
        initialized = true;
        if (notify) subscribers.forEach(schedule);
      }
    },
    owner: observer,
    context,
    sources: [],
    cleanups: [],
    children: [],
    destroyed: false,
    queued: false,
    memo: true,
  };
  observer?.children.push(computation);
  computation.run();
  return () => {
    if (computation.queued) computation.run();
    follow(subscribers);
    return value;
  };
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
  batching++;
  while (memos.runNext() || effects.runNext()) {}
  batching--;
}

function dispose(computation: Computation) {
  computation.sources.forEach((subscribers) => subscribers.delete(computation));
  computation.sources = [];
  computation.children.forEach(destroy);
  computation.children = [];
  computation.cleanups.splice(0).forEach((cleanup) => attempt(cleanup));
}

function destroy(computation: Computation) {
  computation.destroyed = true;
  computation.queued = false;
  dispose(computation);
}
