import { useCallback, useEffect, useState } from "react";
import { findLeftovers, inspectApp, listApps, revealItem, type AppInfo, type Group, type Report } from "../api";
import { Review } from "../components/Review";
import { Button, Card, Empty, Page, Segmented } from "../components/ui";
import { bytes, homePath } from "../format";
import { choose, GroupList, toggler } from "./Cleanup";
import type { Found } from "./Files";

export function Apps({ apps, setApps, found, setFound, onCleaned }: Found & { apps: AppInfo[] | null; setApps: (a: AppInfo[]) => void }) {
  const [tab, setTab] = useState<"apps" | "left">("apps");
  const [error, setError] = useState("");
  const groups = found.leftovers;
  const load = useCallback(() => void listApps().then(setApps, (e) => setError(String(e))), [setApps]);
  useEffect(() => { if (!apps) load(); }, [apps, load]);
  useEffect(() => {
    if (tab === "left" && !groups) findLeftovers().then((g) => setFound((f) => ({ ...f, leftovers: g })), (e) => setError(String(e)));
  }, [tab, groups, setFound]);
  // An app that was just removed may have left something behind.
  const done = (r: Report) => { onCleaned(r); setFound(({ leftovers: _, ...rest }) => rest); load(); };
  const tabs = <Segmented label="Show" value={tab} onChange={setTab} options={[["apps", "Installed"], ["left", "Leftovers"]]} />;
  if (tab === "apps" ? !apps : !groups) return (
    <Page title="Apps" actions={tabs}><Empty title={error || (tab === "apps" ? "Looking at your apps…" : "Looking for leftovers…")}>{tab === "left" && "If macOS asks for access, this continues once you answer."}</Empty></Page>
  );
  return tab === "apps" ? <Uninstall apps={apps!} tabs={tabs} onDone={done} /> : <Leftovers groups={groups!} tabs={tabs} onDone={done} />;
}

function Uninstall({ apps, tabs, onDone }: { apps: AppInfo[]; tabs: React.ReactNode; onDone: (r: Report) => void }) {
  const [app, setApp] = useState<AppInfo | null>(null);
  const [group, setGroup] = useState<Group | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [error, setError] = useState("");
  const [review, setReview] = useState(false);
  const [query, setQuery] = useState("");
  const toggle = toggler(setPicked);
  const chosen = choose(group ? [group] : [], picked);
  const removing = !!group && picked.has(group.items[0].key);

  useEffect(() => {
    if (!app) return;
    let live = true;
    setGroup(null);
    setError("");
    inspectApp(app.path).then((g) => { if (live) { setGroup(g); setPicked(new Set(g.items.filter((i) => i.on).map((i) => i.key))); } }, (e) => live && setError(String(e)));
    return () => { live = false; };
  }, [app]);

  return (
    <Page title="Apps" sub="Remove an app together with everything it stored." actions={tabs} footer={group && <>
      <span className="num text-muted"><b className="text-[15px] font-semibold text-ink">{bytes(chosen[0]?.size ?? 0)}</b> {removing ? `with ${app?.name}` : `of data. ${app?.name} stays, as if newly installed`}</span>
      <Button primary disabled={!chosen.length} onClick={() => setReview(true)}>{removing ? "Uninstall" : "Reset"}</Button>
    </>}>
      <div className="grid h-full grid-cols-[250px_minmax(0,1fr)] gap-4">
        <Card className="flex min-h-0 flex-col">
          <input type="search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search apps" aria-label="Search apps" className="m-2 h-8 shrink-0 rounded-lg bg-bg px-3 placeholder:text-muted" />
          <div className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-1.5">
            {apps.filter((a) => a.name.toLowerCase().includes(query.toLowerCase())).map((a) => (
              <button key={a.path} type="button" aria-pressed={a.path === app?.path} onClick={() => setApp(a)}
                className={`flex w-full items-baseline justify-between gap-3 rounded-lg px-3 py-1.5 text-left focus-visible:-outline-offset-2 ${a.path === app?.path ? "bg-raise" : "hover:bg-bg"}`}>
                <span className="min-w-0"><span className="block truncate">{a.name}</span><span className="block truncate text-[12px] text-muted">{a.from}{a.version && `, ${a.version}`}</span></span>
                <span className="num shrink-0 text-[12px] text-muted">{bytes(a.size)}</span>
              </button>
            ))}
          </div>
        </Card>
        {!group ? <Empty title={error || (app ? "Looking for its data…" : "Choose an app")}>{!app && "You'll see everything it stored before anything is removed."}</Empty> : (
          <Card className="max-h-full self-start overflow-y-auto! divide-y divide-line">
            {group.items.map((i) => (
              <div key={i.key} className="flex items-center gap-3.5 px-5 py-2.5">
                <input type="checkbox" aria-label={`Select ${i.path}`} checked={picked.has(i.key)} onChange={(e) => toggle([i], e.target.checked)} />
                <span className="min-w-0 flex-1"><span className="path block" title={i.path}>{homePath(i.path)}</span>{i.note && <span className={`block text-[12px] ${i.on ? "text-muted" : "text-note"}`}>{i.note}</span>}</span>
                <span className="num shrink-0">{bytes(i.size)}</span>
                <button type="button" aria-label={`Show ${i.path} in Finder`} onClick={() => void revealItem(i.key)} className="text-muted hover:text-ink">Show</button>
              </div>
            ))}
          </Card>
        )}
      </div>
      {review && <Review picked={chosen} onClose={() => { setReview(false); }} onDone={(r) => { if (r.results.some((s) => s.status === "done")) { setApp(null); setGroup(null); } onDone(r); }} />}
    </Page>
  );
}

function Leftovers({ groups, tabs, onDone }: { groups: Group[]; tabs: React.ReactNode; onDone: (r: Report) => void }) {
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [review, setReview] = useState(false);
  const chosen = choose(groups, picked);
  const count = chosen.reduce((s, c) => s + c.count, 0);
  return (
    <Page title="Apps" sub="What removed apps left behind. Check each one, as nothing is certain without the app." actions={tabs} footer={<>
      <span className="num text-muted">{count ? <><b className="text-[15px] font-semibold text-ink">{count}</b> selected</> : "Nothing selected"}</span>
      <Button primary disabled={!count} onClick={() => setReview(true)}>Review</Button>
    </>}>
      {groups.length === 0 ? <Empty title="No leftovers found" /> : <GroupList groups={groups} picked={picked} setPicked={setPicked} />}
      {review && <Review picked={chosen} onClose={() => setReview(false)} onDone={(r) => { setPicked(new Set()); onDone(r); }} />}
    </Page>
  );
}
