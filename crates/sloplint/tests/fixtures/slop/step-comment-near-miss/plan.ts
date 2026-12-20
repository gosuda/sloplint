// Step 1: comments outside a function body
// Step 2: are not steps of that body

export function plan(): number[] {
  // The pipeline runs in this order:
  // 1. Parse the input
  // 2. Validate it
  const steps = [1, 2];
  // Steps 1 and 2 above share one buffer.
  return steps; // 3) trailing comments do not count
}

export function single(): number {
  // Step 1: a lone step is not a sequence
  return 1;
}

export function allowed(): number {
  // sloplint-allow(slop/step-comment): kept to match the runbook
  // Step 1: load
  const a = 1;
  // Step 2: check
  const b = a + 1;
  // Step 3: save
  return b;
}

export function archiveField(year: 2024 | 2025): string {
  // Schema 1.5 stores the original file name.
  const legacy = "filename";
  // Schema 2.0 uses a shorter key.
  const current = "name";
  // 2024. Archives still used the legacy format.
  if (year === 2024) return legacy;
  // 2025. All writers switched to the new format.
  return current;
}

export function retryLimit(status: number, time: string): number {
  // HTTP 200: the upload already exists.
  if (status === 200) return 0;
  // HTTP 201: the upload was created.
  if (status === 201) return 0;
  // At 09:30 the support desk opens.
  const staffed = time >= "09:30";
  // At 17:45 the overnight policy takes effect.
  const overnight = !staffed || time >= "17:45";
  // Retry 1 time during staffed hours.
  if (!overnight) return 1;
  // Retry 2 times overnight.
  return 2;
}

export function prepareTags(input: string): string[] {
  // Phase 1: split the record
  const tags = input.split(",");
  // Normalization rules:
  // Round 1: trim whitespace
  // Round 2: fold case
  const normalized = tags.map(tag => tag.trim().toLowerCase());
  // Stage 2: discard empty tags
  return normalized.filter(Boolean);
}

export function publishTags(tags: string[]): string {
  // Phase 2: format the record
  const copy = tags.slice();
  // Pass 1: sort alphabetically
  copy.sort((left, right) => left.localeCompare(right)); // Pass 2: join the tags
  return copy.join(", ");
}

export function undoEdits(text: string): string {
  // Step 2: remove the closing quote
  const head = text.slice(0, -1);
  // Step 2: remove the opening quote
  const body = head.slice(1);
  // Step 1: restore line breaks
  return body.replace(/\\n/g, "\n");
}

export function readRecord(data: DataView, version: "v1.beta" | "v2.stable"): string | number[] {
  // 16-bit integers identify the channel.
  const channel = data.getUint16(0);
  // 32-bit integers store the sample count.
  const count = data.getUint32(2);
  // v1.beta uses text.
  if (version === "v1.beta") return `${channel},${count}`;
  // v2.stable uses rows.
  return [channel, count];
}

export function coresForJob(size: "small" | "large"): 1 | 2 {
  // Use 1 CPU core for small jobs.
  if (size === "small") return 1;
  // Use 2 CPU cores for large jobs.
  return 2;
}

export function retryDelayMs(attempt: number): number {
  // Wait 1s
  if (attempt === 1) return 1000;
  // Wait 2s
  return 2000;
}

export function cacheLimitBytes(availableBytes: number): number {
  // 16MB
  if (availableBytes < 64_000_000) return 16_000_000;
  // 32MB
  return 32_000_000;
}

export function memoryBytes(environment: "staging" | "production"): number {
  // Use 1 GiB for staging
  if (environment === "staging") return 2 ** 30;
  // Use 2 GiB for production
  return 2 ** 31;
}

export function writtenPlan(): string[] {
  // 1. Prepare the build

  // 2. Upload the archive
  return ["build", "upload"];
}

export function bundle(names: string[]): string {
  // Step 1: Trim the names
  // Step 2: Discard empty entries
  const active = names.map(name => name.trim()).filter(Boolean);
  // Step 3: Join the names
  return active.join(",");
}

export function routeKey(path: string): string {
  // Step 1: Decode because clients escape reserved characters.
  const decoded = decodeURIComponent(path);
  // Step 2: Fold case because routes are case insensitive.
  return decoded.toLowerCase();
}

export function initials(first: string, last: string): string {
  // A
  const given = first.charAt(0);
  // B
  return given + last.charAt(0);
}
