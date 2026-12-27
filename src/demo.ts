import type { Group, Risk, Area, Summary, Tick, View, Volume } from "./api";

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
  key, area, name, detail, method, risk, size: items.reduce((s, i) => s + i[1] * GB, 0),
  items: items.map(([p, gb, ageDays]) => ({ id: [], path: `/Users/demo/${p}`, size: gb * GB, ageDays })),
});
const groups: Group[] = [
  g("rust", "developer", "Rust build folders", "Rebuilt the next time you compile", "cargo clean", "review", [["Developer/atlas/target", 41, 95], ["Developer/harbor/target", 28, 230], ["Developer/notes-app/target", 17, 820]]),
  g("docker", "developer", "Docker", "Images, build cache and volumes. Volumes can hold databases", "docker builder prune", "personal", [["Library/Containers/com.docker.docker", 59, 35]]),
  g("npm", "developer", "npm cache", "Downloaded again when needed", "npm cache clean --force", "safe", [[".npm", 34, 150]]),
  g("ollama", "developer", "Ollama models", "Models you chose to download", "ollama rm", "personal", [[".ollama/models", 19, 260]]),
  g("node", "developer", "Node modules", "Reinstalled from each project's lockfile", "Direct removal", "review", [["Developer/storefront/node_modules", 6.1, 420], ["Developer/harbor/node_modules", 3.2, 240]]),
  g("xcode", "developer", "Xcode derived data", "Rebuilt the next time you build", "Direct removal", "safe", [["Library/Developer/Xcode/DerivedData", 7.4, 80]]),
  g("brew", "developer", "Homebrew downloads", "Old installers and packages", "brew cleanup", "safe", [["Library/Caches/Homebrew", 1.3, 70]]),
  g("maven", "developer", "Maven", "Shown only for now", "", "review", [[".m2", 0.5, 400]]),
  g("caches", "system", "App caches", "Apps rebuild these as you use them", "Direct removal", "safe", [["Library/Caches/Browser", 9, 8], ["Library/Caches/Electron", 1.6, 300]]),
  g("logs", "system", "App logs and crash reports", "Entries older than 7 days", "Direct removal", "safe", [["Library/Logs/Editor", 0.4, 40]]),
  g("large", "files", "Large and old files", "Over 100 MB and unchanged for 6 months", "Move to Trash", "personal", [["Movies/trip-2023.mov", 14, 1100], ["Movies/screen-recording.mov", 6, 420]]),
].sort((a, b) => b.size - a.size);

export async function scan(onTick: (t: Tick) => void): Promise<Summary> {
  for (let i = 1; i <= 12; i++) {
    await new Promise((r) => setTimeout(r, 100));
    onTick({ files: i * 41_000, bytes: (root.size * i) / 12 });
  }
  return { size: root.size, files: root.files, denied: 3, finishedAt: Date.now() / 1000, groups };
}
