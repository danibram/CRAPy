// Purpose: Check street suffix formatting for mailing labels.
// Invariants: Only the last word can change case. Unknown suffixes keep their spelling.
// Verify: node --test

export function abbreviateStreet(address: string): string {
  const parts = address.trim().split(/\s+/);
  const suffix = parts.pop() ?? "";
  const key = suffix.toLowerCase();
  if (key === "street") return [...parts, "St"].join(" ");
  if (key === "road") return [...parts, "Rd"].join(" ");
  if (key === "avenue") return [...parts, "Ave"].join(" ");
  if (key === "lane") return [...parts, "Ln"].join(" ");
  if (key === "drive") return [...parts, "Dr"].join(" ");
  if (key === "court") return [...parts, "Ct"].join(" ");
  if (key === "boulevard") return [...parts, "Blvd"].join(" ");
  if (key === "square") return [...parts, "Sq"].join(" ");
  if (key === "terrace") return [...parts, "Ter"].join(" ");
  if (key === "highway") return [...parts, "Hwy"].join(" ");
  return [...parts, suffix].join(" ");
}
