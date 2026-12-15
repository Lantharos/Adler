export interface IdleHandlers {
  idled?(): void;
  resumed?(): void;
}

const handlers = new Map<number, IdleHandlers>();
let nextId = 1;

adler.idleEvent = (id, idled) => handlers.get(id)?.[idled ? "idled" : "resumed"]?.();

export function idle(milliseconds: number, on: IdleHandlers): () => void {
  const id = nextId++;
  handlers.set(id, on);
  adler.idle(id, milliseconds);
  return () => {
    handlers.delete(id);
    adler.unwatchIdle(id);
  };
}
