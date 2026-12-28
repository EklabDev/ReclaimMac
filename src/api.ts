import { Channel, invoke, isTauri } from "@tauri-apps/api/core";

export type Scope = "home" | "disk";
export type Volume = { total: number; free: number };
export type Tick = { files: number; bytes: number };
export type Area = "developer" | "system" | "files" | "photos" | "apps";
export type Risk = "safe" | "review" | "personal";
export type Item = {
  key: string; id: number[] | null; path: string; label: string | null; size: number;
  ageDays: number | null; note: string | null; blocked: string | null; set: string | null; on: boolean;
};
export type Group = {
  key: string; area: Area; name: string; detail: string; method: string; risk: Risk; projects: boolean; size: number; items: Item[];
};
export type Summary = { size: number; files: number; denied: number; finishedAt: number; groups: Group[]; systemData: Part[] };
export type Part = { name: string; detail: string; size: number; screen: string | null; id: number[] | null };
export type AppInfo = { path: string; name: string; id: string; version: string; from: string; size: number };
export type View = {
  id: number[]; name: string; path: string; kind: "folder" | "file" | "rest";
  size: number; files: number; ageDays: number | null; denied: boolean; children: View[];
};

export type Step = { group: string; label: string; method: string; size: number; permanent: boolean };
export type StepResult = { key: string; group: string; label: string; method: string; status: "done" | "skipped" | "failed"; detail: string };
export type Report = { at: number; freed: number; trashed: number; results: StepResult[] };

/** Opened in a browser for design work: no disk access, so a made-up disk is used. */
export const isDemo = !isTauri();
const demo = () => import("./demo");

export const getVolume = async (): Promise<Volume> => (isDemo ? (await demo()).volume : invoke("volume"));

function ticks(onTick: (t: Tick) => void) {
  const channel = new Channel<Tick>();
  channel.onmessage = onTick;
  return channel;
}

export async function startScan(scope: Scope, onTick: (t: Tick) => void): Promise<Summary> {
  if (isDemo) return (await demo()).scan(onTick);
  return invoke("start_scan", { scope, onTick: ticks(onTick) });
}

export const cancelScan = async () => { if (!isDemo) await invoke("cancel_scan"); };
export const getView = async (id: number[]): Promise<View> => (isDemo ? (await demo()).view(id) : invoke("storage_view", { id }));
export const reveal = async (id: number[]) => { if (!isDemo) await invoke("reveal", { id }); };

export const prepareClean = async (keys: string[], share = false): Promise<Step[]> =>
  (isDemo ? (await demo()).prepare(keys) : await invoke<{ steps: Step[] }>("prepare_clean", { keys, share })).steps;
export async function runClean(onStep: (n: number) => void): Promise<Report> {
  if (isDemo) return (await demo()).clean(onStep);
  const channel = new Channel<number>();
  channel.onmessage = onStep;
  return invoke("run_clean", { onStep: channel });
}
export const stopClean = async () => { if (!isDemo) await invoke("stop_clean"); };
export const getHistory = async (): Promise<Report[]> => (isDemo ? (await demo()).history() : invoke("history"));

export const findDuplicates = async (onTick: (t: Tick) => void): Promise<Group[]> =>
  (isDemo ? (await demo()).duplicates() : invoke("find_duplicates", { onTick: ticks(onTick) }));
export const findPhotos = async (library: boolean, onTick: (t: Tick) => void): Promise<Group[]> =>
  (isDemo ? (await demo()).photos(library) : invoke("find_photos", { library, onTick: ticks(onTick) }));
export const getThumbnail = async (key: string): Promise<Blob> =>
  (isDemo ? (await demo()).thumbnail(key) : new Blob([await invoke<ArrayBuffer>("thumbnail", { key })], { type: "image/jpeg" }));
export const listApps = async (): Promise<AppInfo[]> => (isDemo ? (await demo()).apps() : invoke("list_apps"));
export const findLeftovers = async (): Promise<Group[]> => (isDemo ? (await demo()).leftovers() : invoke("find_leftovers"));
export const inspectApp = async (path: string): Promise<Group> => (isDemo ? (await demo()).inspect(path) : invoke("inspect_app", { path }));
export const revealItem = async (key: string) => { if (!isDemo) await invoke("reveal_item", { key }); };
export const hasFullDiskAccess = async (): Promise<boolean> => (isDemo ? false : invoke("full_disk_access"));
export const openSettings = async (pane: "disk" | "photos") => { if (!isDemo) await invoke("open_settings", { pane }); };
