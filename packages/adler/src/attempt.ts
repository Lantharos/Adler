export function attempt<T extends unknown[]>(work: (...values: T) => void, ...values: T): void {
  try {
    work(...values);
  } catch (error) {
    adler.log(`adler: ${error instanceof Error ? error.stack : error}`);
  }
}

export function notify<T>(listeners: Set<(value: T) => void>, value: T): void {
  for (const listener of [...listeners]) if (listeners.has(listener)) attempt(listener, value);
}
