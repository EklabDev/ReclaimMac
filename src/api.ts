import { Channel, invoke, isTauri } from "@tauri-apps/api/core";

export type Scope = "home" | "disk";
export type Volume = { total: number; free: number };
export type Tick = { files: number; bytes: number };
export type Area = "developer" | "system" | "files";
export type Risk = "safe" | "review" | "personal";
export type Item = { id: number[]; path: string; size: number; ageDays: number | null };
export type Group = {
  key: string; area: Area; name: string; detail: string; method: string; risk: Risk; size: number; items: Item[];
};
export type Summary = { size: number; files: number; denied: number; finishedAt: number; groups: Group[] };
export type View = {
  id: number[]; name: string; path: string; kind: "folder" | "file" | "rest";
  size: number; files: number; ageDays: number | null; denied: boolean; children: View[];
};

/** Opened in a browser for design work: no disk access, so a made-up disk is used. */
export const isDemo = !isTauri();
const demo = () => import("./demo");

export const getVolume = async (): Promise<Volume> => (isDemo ? (await demo()).volume : invoke("volume"));

export async function startScan(scope: Scope, onTick: (t: Tick) => void): Promise<Summary> {
  if (isDemo) return (await demo()).scan(onTick);
  const channel = new Channel<Tick>();
  channel.onmessage = onTick;
  return invoke("start_scan", { scope, onTick: channel });
}

export const cancelScan = async () => { if (!isDemo) await invoke("cancel_scan"); };
export const getView = async (id: number[]): Promise<View> => (isDemo ? (await demo()).view(id) : invoke("storage_view", { id }));
export const reveal = async (id: number[]) => { if (!isDemo) await invoke("reveal", { id }); };
