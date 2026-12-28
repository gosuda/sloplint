export function total(items: number[]): number {
  console.log("total", items.length);
  console.log("Debug mode is on");
  console.info(items, "DEBUG");
  return items.length;
}

export function debug(message: string): void {
  console.debug("[DEBUG]", message);
}

export function level(): string {
  return process.env.LEVEL ?? "DEBUG";
}

export const logger = {
  debug: (message: string) => console.log("[DEBUG]", message),
};
