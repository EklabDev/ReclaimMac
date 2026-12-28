import { useState } from "react";
import { findDuplicates, revealItem, type Group, type Item, type Report, type Summary } from "../api";
import { Review } from "../components/Review";
import { Search } from "../components/Search";
import { Button, Card, Empty, Page, Segmented } from "../components/ui";
import { age, bytes, homePath } from "../format";
import { choose, Cleanup, toggler } from "./Cleanup";

export type Found = { found: Record<string, Group[]>; setFound: (f: (old: Record<string, Group[]>) => Record<string, Group[]>) => void; onCleaned: (r: Report) => void };

export const setsOf = (items: Item[]) => {
  const by = new Map<string, Item[]>();
  for (const i of items) by.set(i.set ?? i.key, [...(by.get(i.set ?? i.key) ?? []), i]);
  return [...by.values()];
};

export function Files({ scan, scanning, onScan, found, setFound, onCleaned }: Found & { scan: Summary | null; scanning: boolean; onScan: () => void }) {
  const [tab, setTab] = useState<"old" | "same">("old");
  const tabs = <Segmented label="Show" value={tab} onChange={setTab} options={[["old", "Large and old"], ["same", "Duplicates"]]} />;
  if (tab === "same") return <Duplicates {...{ found, setFound, onCleaned, tabs }} />;
  if (!scan) return <Page title="Files" actions={tabs}><Empty title={scanning ? "Scanning…" : "Nothing scanned yet"} action={!scanning && <Button primary onClick={onScan}>Scan</Button>}>{scanning ? "Results appear here when the scan finishes." : "Scan to find large files, old downloads and installers."}</Empty></Page>;
  return <Cleanup area="files" groups={scan.groups.filter((g) => g.area === "files")} onCleaned={onCleaned} actions={tabs} />;
}

function Duplicates({ found, setFound, onCleaned, tabs }: Found & { tabs: React.ReactNode }) {
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [way, setWay] = useState<"share" | "trash">("share");
  const [review, setReview] = useState(false);
  const group = found.duplicates?.[0];
  const sets = setsOf(group?.items ?? []);
  const toggle = toggler(setPicked);
  const chosen = choose(group ? [{ ...group, method: way === "share" ? "Share storage" : "Move to Trash" }] : [], picked);
  const total = chosen[0]?.size ?? 0;
  const whole = sets.some((s) => s.every((i) => picked.has(i.key)));

  return (
    <Page title="Files" sub="Files with exactly the same content." actions={tabs} footer={group && <>
      <span className="num text-muted">{whole ? <span className="text-note">Keep at least one copy of each file</span> : total ? <><b className="text-[15px] font-semibold text-ink">{bytes(total)}</b> selected</> : "Nothing selected"}</span>
      <span className="flex gap-2">
        <Segmented label="What to do with the copies" value={way} onChange={setWay} options={[["share", "Share storage"], ["trash", "Move to Trash"]]} />
        <Button primary disabled={!total || whole} onClick={() => setReview(true)}>Review</Button>
      </span>
    </>}>
      <Search found={found.duplicates} start={findDuplicates} onFound={(g) => setFound((f) => ({ ...f, duplicates: g }))} label="Find duplicates"
        title="Look for duplicate files" text="Compares the content of your files over 1 MB. Code projects, apps and Library are left out." none="No duplicates found">
        <div className="mb-3 flex items-center justify-between gap-4">
          <p className="text-muted">{way === "share" ? "Sharing storage keeps every file where it is and stores the content once." : "Copies you select go to Trash. One always stays."}</p>
          <button type="button" className="shrink-0 text-accent hover:underline" onClick={() => toggle(sets.flatMap((s) => s.slice(1)), true)}>Select all but the oldest</button>
        </div>
        <div className="grid gap-3">
          {sets.map((s) => (
            <Card key={s[0].set} className="px-5 py-2">
              {s.map((i) => (
                <div key={i.key} className="flex items-center gap-3 py-1.5">
                  <input type="checkbox" aria-label={`Select ${i.path}`} checked={picked.has(i.key)} onChange={(e) => toggle([i], e.target.checked)} />
                  <span className="min-w-0 flex-1"><span className="path block" title={i.path}>{homePath(i.path)}</span>{i.note && <span className="block text-[12px] text-accent">{i.note}</span>}</span>
                  <span className="num shrink-0 text-muted">{i.ageDays !== null && age(i.ageDays)}</span>
                  <span className="num w-16 shrink-0 text-right">{bytes(i.size)}</span>
                  <button type="button" aria-label={`Show ${i.path} in Finder`} onClick={() => void revealItem(i.key)} className="text-muted hover:text-ink">Show</button>
                </div>
              ))}
            </Card>
          ))}
        </div>
      </Search>
      {review && <Review picked={chosen} share={way === "share"} onClose={() => setReview(false)} onDone={(r) => { setPicked(new Set()); onCleaned(r); }} />}
    </Page>
  );
}
