export function deploy(config: string): void {
  // Step 1: Load the config
  const parsed = JSON.parse(config);

  // Step 2: Apply defaults
  // Retries stay low because the endpoint is not idempotent.
  const merged = { retries: 3, ...parsed };

  // Step 3: Send it
  console.log(merged);
}

export function report(result: string) {
  type Callback = (
    // 1. response code
    code: number,
    // 2. response text
    text: string,
  ) => void;
  // 1. Create the handler
  const handler: Callback = (code, text) => console.log(code, text);
  // 2. Deliver the result
  handler(200, result);
}

export function configLines(text: string) {
  /*
   * 第1步：按行拆分配置
   */
  const lines = text.split(/\r?\n/);
  /* 第2步：过滤空行 */
  return lines.filter(line => line.trim() !== "");
}

export function releaseTag(version: string) {
  // Phase #1: Strip the version prefix
  const number = version.replace(/^v/, "");
  // phase 2 - Add the release namespace
  return `release/${number}`;
}

export function formatTargets(names: string[]) {
  // [4] Trim each target
  const targets = names.map(name => name.trim());
  // Note 7: Empty entries are optional targets
  const active = targets.filter(Boolean);
  // (6) Join the remaining targets
  return active.join(", ");
}

export function parseKorean(text: string) {
  // 0단계: 앞뒤 공백 제거
  const trimmed = text.trim();
  // 1단계: 단어 분리
  return trimmed ? trimmed.split(/\s+/) : [];
}

export function transfer(load: () => string, save: (text: string) => void): void {
  // Step 1: `load()`
  const text = load();
  // Step 2: `save()`
  save(text);
}

export function canonicalName(name: string): string {
  // A) **Trim**
  const trimmed = name.trim();
  // B) "Lowercase"
  return trimmed.toLowerCase();
}

export function sortedNames(names: string[]): string[] {
  // I. Copy the names
  const copy = names.slice();
  // II. Sort the copy
  return copy.sort((a, b) => a.localeCompare(b));
}

export function encodePath(path: string): string {
  // First, split the path
  const segments = path.split("/");
  // Finally, encode each segment
  return segments.map(encodeURIComponent).join("/");
}

export function totalBytes(sizes: number[]): number {
  // Phase one: Remove invalid sizes
  const valid = sizes.filter(size => size >= 0);
  // Phase two: Sum the sizes
  return valid.reduce((total, size) => total + size, 0);
}
