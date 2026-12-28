import type { AppInfo, Part, Area, Group, Report, Risk, Step, Summary, Tick, View, Volume } from "./api";

const GB = 1e9;
export const volume: Volume = { total: 994 * GB, free: 40 * GB };

type Spec = [name: string, gb: number, age: number, children?: Spec[]];
const disk: Spec = ["demo", 0, 0, [
  ["Developer", 6, 20, [
    ["atlas", 1, 12, [["target", 41, 95], ["src", 0.4, 3], ["assets", 2.1, 60]]],
    ["harbor", 1, 210, [["target", 28, 230], ["node_modules", 3.2, 240]]],
    ["storefront", 1, 400, [["node_modules", 6.1, 420], [".next", 5.4, 410], ["public", 1.2, 500]]],
    ["notes-app", 0.6, 800, [["target", 17, 820], ["design.sketch", 1.4, 900]]],
    ["playground", 3, 45],
  ]],
  ["Library", 4, 30, [
    ["Application Support", 9, 20, [["Google", 21, 12], ["Editor", 15, 25], ["CAD", 16, 380], ["Chat", 6, 5]]],
    ["Containers", 2, 60, [["com.docker.docker", 59, 35], ["Office", 1.4, 200]]],
    ["Caches", 5, 40, [["Browser", 9, 8], ["Electron", 1.6, 300], ["Homebrew", 1.3, 70]]],
    ["Developer", 1, 100, [["CoreSimulator", 12, 190], ["Xcode", 8, 80]]],
  ]],
  [".npm", 34, 150],
  [".ollama", 19, 260],
  ["Movies", 2, 500, [["trip-2023.mov", 14, 1100], ["screen-recording.mov", 6, 420]]],
  ["Pictures", 24, 640],
  ["Downloads", 5, 210],
  ["Documents", 7, 330],
]];

function build([name, own, age, kids = []]: Spec, id: number[], path: string): View {
  const children = kids.map((k, i) => build(k, [...id, i], `${path}/${k[0]}`)).sort((a, b) => b.size - a.size);
  if (kids.length && own) children.push({ id, name: "Smaller items", path, kind: "rest", size: own * GB, files: 900, ageDays: age, denied: false, children: [] });
  const size = own * GB + children.filter((c) => c.kind !== "rest").reduce((s, c) => s + c.size, 0);
  const ageDays = kids.length ? Math.round(children.reduce((s, c) => s + c.size * (c.ageDays ?? 0), 0) / size) : age;
  const kind = /\.(mov|sketch)$/.test(name) ? "file" : "folder";
  return { id, name, path, kind, size, files: Math.round(size / 9e5), ageDays, denied: false, children };
}
const root = build(disk, [], "/Users/demo");

const find = (v: View, id: number[]): View | undefined =>
  v.kind !== "rest" && v.id.join() === id.join() ? v : v.children.map((c) => (c.kind === "rest" ? undefined : find(c, id))).find(Boolean);

export const view = (id: number[]) => {
  const cut = (v: View, d: number): View => ({ ...v, children: d ? v.children.map((c) => cut(c, d - 1)) : [] });
  return cut(find(root, id) ?? root, 2);
};

const g = (key: string, area: Area, name: string, detail: string, method: string, risk: Risk, items: [string, number, number][]): Group => ({
  key, area, name, detail, method, risk, projects: ["rust", "node"].includes(key), size: items.reduce((s, i) => s + i[1] * GB, 0),
  items: items.map(([p, gb, ageDays]) => ({
    key: `${key}:${p}`, id: [], path: `/Users/demo/${p}`, label: null, size: gb * GB, ageDays,
    note: p.includes("harbor/target") ? "Installers are kept" : null, blocked: p.includes("Browser") ? "Managed by macOS" : null, set: null, on: risk === "safe" && !p.includes("Browser"),
  })),
});
const groups: Group[] = [
  g("rust", "developer", "Rust build folders", "Rebuilt the next time you compile", "cargo clean", "review", [["Developer/atlas/target", 41, 95], ["Developer/harbor/target", 28, 230], ["Developer/notes-app/target", 17, 820]]),
  g("docker", "developer", "Docker", "Images, build cache and volumes. Volumes can hold databases", "docker builder prune", "personal", [["Library/Containers/com.docker.docker", 59, 35]]),
  g("npm", "developer", "npm cache", "Downloaded again when needed", "npm cache clean --force", "safe", [[".npm", 34, 150]]),
  g("ollama", "developer", "Ollama models", "Models you chose to download", "ollama rm", "personal", [[".ollama/models", 19, 260]]),
  g("lmstudio", "developer", "LM Studio models", "Models you chose to download", "Move to Trash", "personal", [[".lmstudio/models/demo/small-model", 11, 120], [".lmstudio/models/demo/large-model", 17, 200]]),
  g("node", "developer", "Node modules", "Reinstalled from each project's lockfile", "Direct removal", "review", [["Developer/storefront/node_modules", 6.1, 420], ["Developer/harbor/node_modules", 3.2, 240]]),
  g("xcode", "developer", "Xcode derived data", "Rebuilt the next time you build", "Direct removal", "safe", [["Library/Developer/Xcode/DerivedData", 7.4, 80]]),
  g("brew", "developer", "Homebrew downloads", "Old installers and packages", "brew cleanup", "safe", [["Library/Caches/Homebrew", 1.3, 70]]),
  g("maven", "developer", "Maven", "ReclaimMac can't clean this yet", "", "review", [[".m2", 0.5, 400]]),
  g("caches", "system", "App caches", "Apps rebuild these as you use them", "Direct removal", "safe", [["Library/Caches/Browser", 9, 8], ["Library/Caches/Electron", 1.6, 300]]),
  g("applemail", "system", "Apple Mail", "Deleting its files could damage your mail. In Mail, choose Mailbox, then Erase Deleted Items or Erase Junk Mail. This also removes them from the server", "", "personal", [["Library/Mail", 3, 10]]),
  g("sharedtemp", "system", "Shared temporary files", "Working files that tools such as Claude Code left in /tmp", "Direct removal", "review", [["../../private/tmp/demo-build", 22, 5]]),
  g("logs", "system", "App logs and crash reports", "Entries older than 7 days", "Direct removal", "safe", [["Library/Logs/Editor", 0.4, 40]]),
  g("large", "files", "Large and old files", "Over 100 MB and unchanged for 6 months", "Move to Trash", "personal", [["Movies/trip-2023.mov", 14, 1100], ["Movies/screen-recording.mov", 6, 420]]),
].sort((a, b) => b.size - a.size);

export async function scan(onTick: (t: Tick) => void): Promise<Summary> {
  for (let i = 1; i <= 12; i++) {
    await new Promise((r) => setTimeout(r, 100));
    onTick({ files: i * 41_000, bytes: (root.size * i) / 12 });
  }
  return { size: root.size, files: root.files, denied: 3, finishedAt: Date.now() / 1000, groups, systemData };
}

const systemData: Part[] = [
  { name: "Developer tools", detail: "Package caches, simulators and containers", size: 121 * GB, screen: "developer", id: null },
  { name: "Data stored by apps", detail: "Settings, documents and databases kept in Library", size: 74 * GB, screen: "apps", id: null },
  { name: "Caches, logs and temporary files", detail: "Listed above", size: 11 * GB, screen: null, id: null },
  { name: "macOS activity logs", detail: "macOS limits their size and removes the oldest itself", size: 3 * GB, screen: "map", id: [0, 0] },
  { name: "Sleep image and virtual memory", detail: "Managed by macOS. A restart may shrink it", size: 2.1 * GB, screen: null, id: null },
];
const extra: Group[] = [];
const keep = (list: Group[]) => { extra.push(...list); return list; };
const sets = (group: Group, make: (i: number) => { set: string; note: string | null }) => ({ ...group, items: group.items.map((i, n) => ({ ...i, label: group.area === "photos" ? i.path.split("/").pop()! : null, ...make(n) })) });
const pause = () => new Promise((r) => setTimeout(r, 400));
export async function duplicates() {
  await pause();
  return keep([sets(g("duplicates", "files", "Duplicates", "Files with exactly the same content", "Move to Trash", "personal", [["Documents/talk.key", 1.2, 400], ["Desktop/talk copy.key", 1.2, 390], ["Movies/export.mov", 0.8, 90], ["Downloads/export.mov", 0.8, 80], ["Desktop/export (1).mov", 0.8, 80]]), (n) => ({ set: n < 2 ? "a" : "b", note: n === 0 || n === 2 ? "Oldest copy" : null }))]);
}
export async function photos(library: boolean) {
  await pause();
  const p = library ? "lib" : "", m = library ? "Move to Recently Deleted" : "Move to Trash";
  return keep([
    sets(g(p + "similar", "photos", "Similar photos", "Close matches, side by side", m, "personal", [["Pictures/IMG_2041.HEIC", 0.0034, 50], ["Pictures/IMG_2042.HEIC", 0.0031, 50], ["Pictures/IMG_2043.HEIC", 0.0028, 50], ["Pictures/IMG_3107.HEIC", 0.004, 90], ["Pictures/IMG_3108.HEIC", 0.0037, 90]]), (n) => ({ set: n < 3 ? "a" : "b", note: n === 0 || n === 3 ? "Best to keep" : "4032 × 3024" })),
    g(p + "screenshots", "photos", "Screenshots", "Pictures of your screen", m, "personal", [["Desktop/Screenshot 1.png", 0.002, 20], ["Desktop/Screenshot 2.png", 0.0016, 200]]),
  ]);
}
export function thumbnail(key: string) {
  const b = /3107|3108/.test(key), shot = key.includes("Screenshot"), x = Number(key.match(/(\d)\./)?.[1] ?? 0) * 3;
  const art = shot ? `<rect width="120" height="80" fill="#dfe5ea"/><rect x="14" y="12" width="92" height="56" rx="4" fill="#fff"/><rect x="22" y="22" width="${40 + x}" height="5" fill="#8a97a3"/>`
    : `<rect width="120" height="80" fill="${b ? "#a9c9dc" : "#f0c9a0"}"/><circle cx="${74 + x}" cy="26" r="9" fill="#fff6e0"/><path d="M0 62 L${28 + x} 34 L${56 + x} 58 L${80 + x} 42 L120 64 V80 H0Z" fill="${b ? "#3f5f78" : "#5c7a6a"}"/>`;
  return new Blob([`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 80" width="480" height="320">${art}</svg>`], { type: "image/svg+xml" });
}
export async function apps(): Promise<AppInfo[]> {
  await pause();
  return [["Studio", "Homebrew", 1.8], ["Notes", "App Store", 0.4], ["Chat", "Downloaded", 0.3]].map(([n, from, gb]) => ({ path: `/Applications/Sample ${n}.app`, name: `Sample ${n}`, id: `com.sample.${n}`, version: "3.2", from: String(from), size: Number(gb) * GB }));
}
export async function leftovers() {
  await pause();
  return keep([
      { ...g("leftovers", "apps", "Leftovers", "Data from apps that are no longer installed", "Move to Trash", "personal", [["Library/Application Support/org.gone.tool", 1.4, 700]]) },
      { ...g("startup", "apps", "Broken startup items", "They try to start apps that were removed", "Move to Trash", "review", [["Library/LaunchAgents/com.gone.helper.plist", 0.000001, 700]]) },
    ]);
}
export async function inspect(path: string): Promise<Group> {
  await pause();
  const name = path.split("/").pop()!.replace(".app", "");
  const group = g("app", "apps", "Uninstall", "The app and what it stored", "Move to Trash", "personal", [[`../../Applications/${name}.app`, 1.8, 0], [`Library/Application Support/com.sample`, 2.3, 0], ["Library/Caches/com.sample", 0.9, 0], ["Library/Group Containers/TEAM.sample", 0.3, 0]]);
  group.items.forEach((i, n) => { i.on = n < 3; i.ageDays = null; if (n === 0) i.path = path; if (n === 3) i.note = "May be shared with other apps from the same developer"; });
  return keep([group])[0];
}

let steps: (Step & { key: string })[] = [];
const past: Report[] = [];
export function prepare(keys: string[]) {
  steps = [...groups, ...extra].flatMap((g) => g.items.filter((i) => keys.includes(i.key)).map((i) => ({ key: i.key, group: g.name, label: i.label ?? i.path, method: g.method, size: i.size, permanent: g.method !== "Move to Trash" })));
  return { steps };
}
export async function clean(onStep: (n: number) => void): Promise<Report> {
  for (let i = 0; i < steps.length; i++) { onStep(i); await new Promise((r) => setTimeout(r, 500)); }
  const results = steps.map((s, i) => ({ ...s, status: i === 1 ? "skipped" as const : "done" as const, detail: i === 1 ? "In use by node" : "Removed" }));
  const freed = steps.filter((s, i) => i !== 1 && s.permanent).reduce((t, s) => t + s.size, 0);
  const report = { at: Date.now() / 1000, freed, trashed: 0, results };
  past.unshift(report);
  return report;
}
export const history = () => past;
