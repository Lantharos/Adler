export function attempt<T extends unknown[], R>(work: (...values: T) => R, ...values: T): R | undefined {
  try {
    return work(...values);
  } catch (error) {
    adler.failed(error);
  }
}

export function notify<T extends unknown[]>(listeners: Set<(...values: T) => unknown>, ...values: T): boolean {
  let taken = false;
  for (const listener of [...listeners]) if (listeners.has(listener)) taken = attempt(listener, ...values) === true || taken;
  return taken;
}
