// Purpose: Check street suffix formatting for mailing labels.
// Invariants: Only the last word can change case. Unknown suffixes keep their spelling.
// Verify: node --test

const suffixes = new Map([
  ["street", "St"],
  ["road", "Rd"],
  ["avenue", "Ave"],
  ["lane", "Ln"],
  ["drive", "Dr"],
  ["court", "Ct"],
  ["boulevard", "Blvd"],
  ["square", "Sq"],
  ["terrace", "Ter"],
  ["highway", "Hwy"],
]);

export function abbreviateStreet(address: string): string {
  const parts = address.trim().split(/\s+/);
  const suffix = parts.pop() ?? "";
  const key = suffix.toLowerCase();
  return [...parts, suffixes.get(key) ?? suffix].join(" ");
}
