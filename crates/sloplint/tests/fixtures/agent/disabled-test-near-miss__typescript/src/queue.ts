interface Queue {
  skip(): void;
}

export function advance(queue: Queue): void {
  queue.skip();
}
