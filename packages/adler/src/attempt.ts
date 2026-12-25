export function attempt<T extends unknown[]>(work: (...values: T) => void, ...values: T): void {
  try {
    work(...values);
  } catch (error) {
    adler.failed(error);
  }
}

export function notify<T extends unknown[]>(listeners: Set<(...values: T) => void>, ...values: T): void {
  for (const listener of [...listeners]) if (listeners.has(listener)) attempt(listener, ...values);
}
