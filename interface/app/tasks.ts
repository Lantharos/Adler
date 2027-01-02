import { asError, fail } from "../core/attempt.ts";
import { createEffect, createSignal, onCleanup, untrack, type Accessor } from "../core/signals.ts";

export interface Task<Values extends unknown[], T> {
  /** Does the work. Gives undefined when it failed. */
  run(...values: Values): Promise<T | undefined>;
  busy: Accessor<boolean>;
  /** Why the last run failed. Errors of a task whose `error` nobody asks for go to `onUnhandledError`. */
  readonly error: Accessor<Error | undefined>;
}

/** Work that something on screen starts, such as a button. */
export function createTask<Values extends unknown[], T>(work: (...values: Values) => Promise<T> | T): Task<Values, T> {
  const [running, setRunning] = createSignal(0);
  const failure = createFailure();
  return {
    async run(...values) {
      setRunning((count) => count + 1);
      failure.clear();
      try {
        return await work(...values);
      } catch (error) {
        failure.set(error);
      } finally {
        setRunning((count) => count - 1);
      }
    },
    busy: () => running() > 0,
    get error() {
      return failure.read();
    },
  };
}

export interface Resource<T> {
  /** What was loaded last, or undefined while the first load for a source runs. */
  (): T | undefined;
  loading: Accessor<boolean>;
  /** Why the last load failed. Errors of a resource whose `error` nobody asks for go to `onUnhandledError`. */
  readonly error: Accessor<Error | undefined>;
  /** Loads again, and keeps showing the old value until the new one is there. */
  reload(): void;
}

type Source<S> = Accessor<S | null | undefined | false>;

/**
 * Loads something again whenever what `source` reads changes. Answers that come after it changed are dropped, and nothing loads
 * while it gives null, undefined or false.
 */
export function createResource<S, T>(source: Source<S>, load: (source: S) => Promise<T> | T): Resource<T> {
  const [value, setValue] = createSignal<T | undefined>(undefined);
  const [loading, setLoading] = createSignal(false);
  const failure = createFailure();
  let latest = 0;
  const start = async (from: S) => {
    const turn = ++latest;
    setLoading(true);
    failure.clear();
    try {
      const loaded = await load(from);
      if (turn === latest) setValue(() => loaded);
    } catch (error) {
      if (turn === latest) failure.set(error);
    }
    if (turn === latest) setLoading(false);
  };
  const wanted = (from: S | null | undefined | false): from is S => from !== null && from !== undefined && from !== false;
  createEffect(() => {
    const from = source();
    untrack(() => {
      setValue(undefined);
      if (wanted(from)) return void start(from);
      latest++;
      failure.clear();
      setLoading(false);
    });
  });
  onCleanup(() => latest++);
  const resource = {
    loading,
    get error() {
      return failure.read();
    },
    reload() {
      const from = untrack(source);
      if (wanted(from)) void start(from);
    },
  };
  return Object.defineProperties(() => value(), Object.getOwnPropertyDescriptors(resource)) as Resource<T>;
}

function createFailure() {
  const [error, setError] = createSignal<Error | undefined>(undefined);
  let asked = false;
  return {
    read() {
      asked = true;
      return error;
    },
    set(thrown: unknown) {
      if (asked) setError(asError(thrown));
      else fail(thrown);
    },
    clear: () => setError(undefined),
  };
}
