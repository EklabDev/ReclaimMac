import { useState } from "react";
import { Button, Card, Notice, Page } from "../components/ui";
import { bytes } from "../format";

const MB = 1e6;
type Data = [name: string, where: string, size: number, on: boolean, why?: string];
const APPS: { name: string; from: string; size: number; data: Data[] }[] = [
  { name: "Sample Studio", from: "Homebrew", size: 1840 * MB, data: [
    ["App data", "~/Library/Application Support/com.sample.studio", 2300 * MB, true],
    ["Caches and logs", "~/Library/Caches/com.sample.studio", 910 * MB, true],
    ["Settings", "~/Library/Preferences/com.sample.studio.plist", 0.04 * MB, true],
    ["Startup item", "~/Library/LaunchAgents/com.sample.studio.helper.plist", 0.01 * MB, true],
    ["Shared data", "~/Library/Group Containers/TEAM.sample", 340 * MB, false, "Sample Notes also uses this"],
  ] },
  { name: "Sample Notes", from: "App Store", size: 210 * MB, data: [
    ["App data", "~/Library/Containers/com.sample.notes", 480 * MB, false, "Contains documents"],
    ["Caches and logs", "~/Library/Caches/com.sample.notes", 60 * MB, true],
  ] },
  { name: "Sample Chat", from: "Dragged to Applications", size: 420 * MB, data: [
    ["App data", "~/Library/Application Support/Sample Chat", 1200 * MB, true],
  ] },
];

export function Apps() {
  const [at, setAt] = useState(0);
  const app = APPS[at];
  const [off, setOff] = useState<Set<string>>(() => new Set(APPS.flatMap((a) => a.data.filter((d) => !d[3]).map((d) => d[1]))));
  const total = app.size + app.data.reduce((s, d) => s + (off.has(d[1]) ? 0 : d[2]), 0);
  return (
    <Page title="Apps" sub="Remove an app together with everything it stored." footer={<>
      <span className="num text-muted"><b className="text-[15px] font-semibold text-ink">{bytes(total)}</b> with {app.name}</span>
      <Button primary disabled>Uninstall</Button>
    </>}>
      <Notice>Design preview with made-up apps. The working uninstaller arrives in phase 7.</Notice>
      <div className="grid grid-cols-[240px_1fr] items-start gap-4">
        <Card className="p-1.5">
          {APPS.map((a, i) => (
            <button key={a.name} type="button" aria-pressed={i === at} onClick={() => setAt(i)}
              className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left ${i === at ? "bg-raise" : "hover:bg-bg"}`}>
              <span aria-hidden className="grid size-8 shrink-0 place-content-center rounded-lg bg-accent font-semibold text-on-accent">{a.name[7]}</span>
              <span className="min-w-0"><span className="block truncate font-medium">{a.name}</span><span className="block truncate text-[12px] text-muted">{a.from}</span></span>
            </button>
          ))}
        </Card>
        <Card className="divide-y divide-line">
          <div className="flex items-center justify-between px-5 py-3"><span className="font-medium">{app.name}.app</span><span className="num">{bytes(app.size)}</span></div>
          {app.data.map(([name, where, size, , why]) => (
            <label key={where} className="flex items-center gap-3.5 px-5 py-2.5">
              <input type="checkbox" checked={!off.has(where)} onChange={() => setOff((o) => { const n = new Set(o); if (!n.delete(where)) n.add(where); return n; })} />
              <span className="min-w-0 flex-1">{name}<span className="path block text-[12px] text-muted">{where}</span>{why && <span className="block text-[12px] text-note">{why}</span>}</span>
              <span className="num shrink-0">{bytes(size)}</span>
            </label>
          ))}
        </Card>
      </div>
    </Page>
  );
}

const SCENES = [
  { title: "Similar shots", sky: "#f0c9a0", sun: "#fff3d6", land: "#5c7a6a", shift: [0, 5, -6], step: 0.3 },
  { title: "Exact duplicates", sky: "#a9c9dc", sun: "#ffffff", land: "#3f5f78", shift: [0, 0], step: 0 },
];

export function Photos() {
  return (
    <Page title="Photos" sub="Compare close matches and keep the best one." footer={<><span className="text-muted">Nothing selected</span><Button primary disabled>Review</Button></>}>
      <Notice>Design preview with drawn pictures. Photo matching arrives in phase 6. Nothing is ever selected for you.</Notice>
      <div className="grid gap-7">
        {SCENES.map((s) => (
          <section key={s.title}>
            <h2 className="mb-2.5 text-[14px] font-medium">{s.title} <span className="num font-normal text-muted">{s.shift.length} photos</span></h2>
            <div className="grid grid-cols-3 gap-3">
              {s.shift.map((x, i) => (
                <label key={i} className="block">
                  <span className="relative block overflow-hidden rounded-xl">
                    <svg viewBox="0 0 120 80" className="block w-full" role="img" aria-label={`Sample photo ${i + 1}`}>
                      <rect width="120" height="80" fill={s.sky} /><circle cx={84 + x} cy="26" r="9" fill={s.sun} />
                      <path d={`M0 62 L${34 + x} 34 L${62 + x} 58 L${86 + x} 42 L120 64 V80 H0Z`} fill={s.land} />
                    </svg>
                    <input type="checkbox" className="absolute top-2.5 right-2.5" aria-label={`Select photo ${i + 1}`} />
                  </span>
                  <span className="mt-1.5 flex justify-between text-[12px] text-muted"><span>{i === 0 ? <span className="text-accent">Best to keep</span> : `IMG_20${i}4.HEIC`}</span><span className="num">{(3.4 - i * s.step).toFixed(1)} MB</span></span>
                </label>
              ))}
            </div>
          </section>
        ))}
      </div>
    </Page>
  );
}
