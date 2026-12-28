import { Channel, invoke, isTauri } from "@tauri-apps/api/core";

export type Scope = "home" | "disk";
export type Volume = { total: number; free: number };
export type Tick = { files: number; bytes: number };
export type Area = "developer" | "system" | "files";
export type Risk = "safe" | "review" | "personal";
export type Item = {
  key: string; id: number[] | null; path: string; label: string | null; size: number;
  ageDays: number | null; note: string | null; blocked: string | null;
};
export type Group = {
  key: string; area: Area; name: string; detail: string; method: string; risk: Risk; projects: boolean; size: number; items: Item[];
};
export type Summary = { size: number; files: number; denied: number; finishedAt: number; groups: Group[] };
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

export async function startScan(scope: Scope, onTick: (t: Tick) => void): Promise<Summary> {
  if (isDemo) return (await demo()).scan(onTick);
  const channel = new Channel<Tick>();
  channel.onmessage = onTick;
  return invoke("start_scan", { scope, onTick: channel });
}

export const cancelScan = async () => { if (!isDemo) await invoke("cancel_scan"); };
export const getView = async (id: number[]): Promise<View> => (isDemo ? (await demo()).view(id) : invoke("storage_view", { id }));
export const reveal = async (id: number[]) => { if (!isDemo) await invoke("reveal", { id }); };

export const prepareClean = async (keys: string[]): Promise<Step[]> =>
  (isDemo ? (await demo()).prepare(keys) : await invoke<{ steps: Step[] }>("prepare_clean", { keys })).steps;
export async function runClean(onStep: (n: number) => void): Promise<Report> {
  if (isDemo) return (await demo()).clean(onStep);
  const channel = new Channel<number>();
  channel.onmessage = onStep;
  return invoke("run_clean", { onStep: channel });
}
export const stopClean = async () => { if (!isDemo) await invoke("stop_clean"); };
export const getHistory = async (): Promise<Report[]> => (isDemo ? (await demo()).history() : invoke("history"));
