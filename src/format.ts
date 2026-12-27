/** Decimal units, matching Finder. */
export function bytes(n: number): string {
  for (const [unit, size] of [["TB", 1e12], ["GB", 1e9], ["MB", 1e6]] as const) {
    if (n >= size) { const v = n / size; return `${v >= 100 || unit === "MB" ? Math.round(v) : v.toFixed(1)} ${unit}`; }
  }
  return `${Math.round(n / 1e3)} KB`;
}
export const count = (n: number) => n.toLocaleString("en");
export const plural = (n: number, one: string, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;
export const homePath = (p: string) => p.replace(/^\/System\/Volumes\/Data/, "").replace(/^\/Users\/[^/]+/, "~") || "/";

export const AGES = ["Under 1 month", "1 to 6 months", "6 to 12 months", "1 to 2 years", "Over 2 years"];
export const ageStep = (d: number | null) => (d === null || d < 30 ? 0 : d < 180 ? 1 : d < 365 ? 2 : d < 730 ? 3 : 4);
export function age(d: number | null): string {
  if (d === null) return "–";
  if (d < 1) return "today";
  if (d < 60) return plural(d, "day");
  if (d < 730) return plural(Math.round(d / 30.4), "month");
  return plural(Math.floor(d / 365), "year");
}
