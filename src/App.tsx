import { AppWindow, Code, Files, Gauge, Image, LayoutDashboard, SlidersHorizontal } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { cancelScan, getVolume, isDemo, startScan, type Scope, type Summary, type Tick, type Volume } from "./api";
import { Button, Empty, Page } from "./components/ui";
import { bytes } from "./format";
import { Cleanup } from "./screens/Cleanup";
import { Overview } from "./screens/Overview";
import { Apps, Photos } from "./screens/Previews";
import { StorageMap } from "./screens/StorageMap";

const NAV = [
  ["overview", "Overview", Gauge], ["map", "Storage map", LayoutDashboard], ["developer", "Developer", Code],
  ["system", "System", SlidersHorizontal], ["apps", "Apps", AppWindow], ["files", "Files", Files], ["photos", "Photos", Image],
] as const;
export type Screen = (typeof NAV)[number][0];

export default function App() {
  const [screen, setScreen] = useState<Screen>("overview");
  const [volume, setVolume] = useState<Volume | null>(null);
  const [scan, setScan] = useState<Summary | null>(null);
  const [tick, setTick] = useState<Tick | null>(null);
  const [scope, setScope] = useState<Scope>("home");
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => getVolume().then(setVolume, (e) => setError(String(e))), []);
  useEffect(() => { void refresh(); }, [refresh]);

  const run = async () => {
    setError(null);
    setTick({ files: 0, bytes: 0 });
    try { setScan(await startScan(scope, setTick)); }
    catch (e) { setError(String(e).includes("cancelled") ? "Scan stopped." : String(e)); }
    setTick(null);
    void refresh();
  };

  const needsScan = !scan && ["map", "developer", "system", "files"].includes(screen);
  const title = NAV.find((n) => n[0] === screen)![1];
  const size = (s: Screen) => scan?.groups.filter((g) => g.area === s).reduce((t, g) => t + g.size, 0) ?? 0;

  return (
    <div className="flex h-full">
      <aside data-tauri-drag-region className="flex w-52 shrink-0 flex-col border-r border-line bg-side px-3 pt-13 pb-4">
        <nav aria-label="Main" className="grid gap-0.5">
          {NAV.map(([id, name, Icon]) => (
            <button key={id} type="button" aria-current={screen === id ? "page" : undefined} onClick={() => setScreen(id)}
              className={`flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-left transition ${screen === id ? "bg-raise font-medium" : "hover:bg-raise/60"}`}>
              <Icon size={16} strokeWidth={1.75} className={screen === id ? "text-accent" : "text-muted"} aria-hidden />
              <span className="flex-1">{name}</span>
              {size(id) > 0 && <span className="num text-[11.5px] font-normal text-muted">{bytes(size(id))}</span>}
            </button>
          ))}
        </nav>
        <p className="mt-auto px-2.5 text-[11.5px] text-muted">{isDemo ? "Browser demo with made-up data" : "Preview build. Reads only."}</p>
      </aside>
      <main className="min-w-0 flex-1">
        {screen === "overview" ? <Overview {...{ volume, scan, tick, error, scope, setScope }} onScan={run} onCancel={() => void cancelScan()} go={setScreen} />
          : needsScan ? <Page title={title}><Empty title={tick ? "Scanning…" : "Nothing scanned yet"} action={!tick && <Button primary onClick={run}>{scope === "home" ? "Scan home folder" : "Scan whole disk"}</Button>}>
              {tick ? "Results appear here when the scan finishes." : error ?? "Scanning only reads your files. It never changes them."}</Empty></Page>
          : screen === "map" ? <StorageMap key={scan!.finishedAt} />
          : screen === "apps" ? <Apps /> : screen === "photos" ? <Photos />
          : <Cleanup key={screen + scan!.finishedAt} area={screen} groups={scan!.groups.filter((g) => g.area === screen)} />}
      </main>
    </div>
  );
}
