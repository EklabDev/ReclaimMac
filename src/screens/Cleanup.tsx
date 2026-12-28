import { ChevronDown } from "lucide-react";
import { useState, type ReactNode } from "react";
import { revealItem, type Area, type Group, type Item, type Report } from "../api";
import { Review } from "../components/Review";
import { Button, Card, Empty, Locked, Page, RiskTag, ViewOnly } from "../components/ui";
import { age, bytes, homePath, plural } from "../format";

const TEXT: Record<"developer" | "system" | "files", { title: string; sub: string }> = {
  developer: { title: "Developer", sub: "Cleaned with each tool's own command where it has one." },
  system: { title: "System", sub: "Caches, logs, mail and backups." },
  files: { title: "Files", sub: "Large files you may have forgotten." },
};

const UNUSED_DAYS = 60;
const usable = (g: Group) => (g.method ? g.items.filter((i) => !i.blocked) : []);
const defaults = (groups: Group[]) => new Set(groups.flatMap(usable).filter((i) => i.on).map((i) => i.key));

/** The ticked items of each group, as the review sheet wants them. */
export const choose = (groups: Group[], picked: Set<string>) => groups.map((group) => {
  const items = group.items.filter((i) => picked.has(i.key));
  return { group, keys: items.map((i) => i.key), count: items.length, size: items.reduce((s, i) => s + i.size, 0) };
}).filter((p) => p.count);

export type Pick = { picked: Set<string>; setPicked: (f: (old: Set<string>) => Set<string>) => void };
export const toggler = (setPicked: Pick["setPicked"]) => (items: Item[], on: boolean) => setPicked((old) => {
  const next = new Set(old);
  for (const i of items) if (on) next.add(i.key); else next.delete(i.key);
  return next;
});

export function GroupList({ groups, picked, setPicked }: { groups: Group[] } & Pick) {
  const [open, setOpen] = useState<string | null>(groups.length === 1 ? groups[0].key : null);
  const toggle = toggler(setPicked);
  return (
        <Card className="divide-y divide-line">
          {groups.map((g) => {
            const n = g.items.filter((i) => picked.has(i.key)).length;
            const can = usable(g);
            const unused = g.projects ? can.filter((i) => (i.ageDays ?? 0) >= UNUSED_DAYS) : [];
            const locked = !can.length;
            // When one reason covers every item, say it without making anyone open the row.
            const why = locked && g.method && g.items.every((i) => i.blocked === g.items[0].blocked) ? g.items[0].blocked : null;
            const expanded = open === g.key;
            return (
              <div key={g.key}>
                <div className="flex items-center gap-3.5 px-5 py-3">
                  {locked ? <Locked /> : <input type="checkbox" aria-label={`Select ${g.name}`} checked={n > 0 && n === can.length}
                    ref={(el) => { if (el) el.indeterminate = n > 0 && n < can.length; }} onChange={(e) => toggle(can, e.target.checked)} />}
                  <button type="button" aria-expanded={expanded} onClick={() => setOpen(expanded ? null : g.key)} className="flex min-w-0 flex-1 items-center gap-4 text-left">
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2"><span className="text-[14px] font-medium">{g.name}</span><RiskTag risk={g.risk} />{locked && <ViewOnly />}</span>
                      <span className={`block text-muted ${locked ? "" : "truncate"}`}>{why ?? g.detail}</span>
                    </span>
                    <span className="num shrink-0 text-[14px] font-medium">{bytes(g.size)}</span>
                    <ChevronDown size={15} aria-hidden className={`shrink-0 text-muted transition ${expanded ? "rotate-180" : ""}`} />
                  </button>
                </div>
                {expanded && (
                  <div className="border-t border-line bg-bg px-5 py-2.5">
                    <p className="flex items-baseline justify-between gap-4 pb-1.5 text-[12px] text-muted"><span>
                      {plural(g.items.length, "item")}. {locked ? "" : /^(Direct|Move|Empty|Share)/.test(g.method) ? `${g.method}.` : <>Uses <code className="text-ink">{g.method}</code>.</>}
                      {g.projects && " Age is time since the project was last edited."}</span>
                      {unused.length > 0 && <button type="button" onClick={() => toggle(unused, true)} className="shrink-0 text-accent hover:underline">Select {unused.length} unused for {UNUSED_DAYS}+ days</button>}
                    </p>
                    {g.items.slice(0, 500).map((i) => (
                      <div key={i.key} className="flex items-center gap-3 py-1">
                        {!g.method || i.blocked ? <Locked /> : <input type="checkbox" aria-label={`Select ${i.label ?? i.path}`} checked={picked.has(i.key)} onChange={(e) => toggle([i], e.target.checked)} />}
                        <span className="min-w-0 flex-1">
                          <span className="flex items-center gap-2"><span className="path" title={i.path}>{i.label ?? homePath(i.path)}</span>{i.blocked && !locked && <ViewOnly />}</span>
                          {(i.blocked ?? i.note) && <span className="block text-[12px] text-muted">{i.blocked ?? i.note}</span>}
                        </span>
                        <span className="num w-20 shrink-0 text-right text-muted">{i.ageDays !== null && age(i.ageDays)}</span>
                        <span className="num w-16 shrink-0 text-right">{bytes(i.size)}</span>
                        <span className="w-9 shrink-0 text-right">{i.path && <button type="button" aria-label={`Show ${i.path} in Finder`} onClick={() => void revealItem(i.key).catch(() => {})} className="text-muted hover:text-ink">Show</button>}</span>
                      </div>
                    ))}
                    {g.items.length > 500 && <p className="py-1 text-muted">and {plural(g.items.length - 500, "smaller item")}</p>}
                  </div>
                )}
              </div>
            );
          })}
        </Card>
  );
}

export function Cleanup({ area, groups, onCleaned, actions, children }: {
  area: Exclude<Area, "photos" | "apps">; groups: Group[]; onCleaned: (r: Report) => void; actions?: ReactNode; children?: ReactNode;
}) {
  const [picked, setPicked] = useState(() => defaults(groups));
  const [review, setReview] = useState(false);
  const t = TEXT[area];
  const chosen = choose(groups, picked);
  const total = chosen.reduce((s, p) => s + p.size, 0);

  return (
    <Page title={t.title} sub={t.sub} actions={actions} footer={<>
      <span className="num text-muted">{total ? <><b className="text-[15px] font-semibold text-ink">{bytes(total)}</b> selected</> : "Nothing selected"}</span>
      <Button primary disabled={!total} onClick={() => setReview(true)}>Review</Button>
    </>}>
      {groups.length === 0 ? <Empty title="Nothing found here">The scan didn't find anything worth reviewing.</Empty> : (
        <GroupList groups={groups} picked={picked} setPicked={setPicked} />
      )}
      {children}
      {review && <Review picked={chosen} onClose={() => setReview(false)} onDone={(rep) => { setPicked(new Set()); onCleaned(rep); }} />}
    </Page>
  );
}
