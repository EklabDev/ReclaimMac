import { ChevronDown } from "lucide-react";
import { useState } from "react";
import { reveal, type Area, type Group, type Item } from "../api";
import { Review } from "../components/Review";
import { Button, Card, Empty, Notice, Page, RiskTag } from "../components/ui";
import { age, bytes, homePath, plural } from "../format";

const TEXT: Record<Area, { title: string; sub: string; later?: string }> = {
  developer: { title: "Developer", sub: "Cleaned with each tool's own command where it has one." },
  system: { title: "System", sub: "Caches and logs, grouped by app.", later: "The System Data breakdown and Email will join this screen in phase 4." },
  files: { title: "Files", sub: "Large files you may have forgotten.", later: "Duplicates, old downloads and installers will join this screen in phase 5." },
};

const defaults = (groups: Group[]) => new Set(groups.filter((g) => g.risk === "safe" && g.method).flatMap((g) => g.items.map((i) => i.path)));

export function Cleanup({ area, groups }: { area: Area; groups: Group[] }) {
  const [picked, setPicked] = useState(() => defaults(groups));
  const [open, setOpen] = useState<string | null>(groups.length === 1 ? groups[0].key : null);
  const [review, setReview] = useState(false);
  const t = TEXT[area];
  const toggle = (items: Item[], on: boolean) => setPicked((old) => {
    const next = new Set(old);
    for (const i of items) if (on) next.add(i.path); else next.delete(i.path);
    return next;
  });
  const chosen = groups.map((group) => {
    const items = group.items.filter((i) => picked.has(i.path));
    return { group, count: items.length, size: items.reduce((s, i) => s + i.size, 0) };
  }).filter((p) => p.count);
  const total = chosen.reduce((s, p) => s + p.size, 0);

  return (
    <Page title={t.title} sub={t.sub} footer={<>
      <span className="num text-muted">{total ? <><b className="text-[15px] font-semibold text-ink">{bytes(total)}</b> selected</> : "Nothing selected"}</span>
      <Button primary disabled={!total} onClick={() => setReview(true)}>Review</Button>
    </>}>
      {groups.length === 0 ? <Empty title="Nothing found here">The scan didn't find anything worth reviewing.</Empty> : (
        <Card className="divide-y divide-line">
          {groups.map((g) => {
            const n = g.items.filter((i) => picked.has(i.path)).length;
            const expanded = open === g.key;
            return (
              <div key={g.key}>
                <div className="flex items-center gap-3.5 px-5 py-3">
                  <input type="checkbox" aria-label={`Select ${g.name}`} disabled={!g.method} checked={n > 0 && n === g.items.length}
                    ref={(el) => { if (el) el.indeterminate = n > 0 && n < g.items.length; }} onChange={(e) => toggle(g.items, e.target.checked)} />
                  <button type="button" aria-expanded={expanded} onClick={() => setOpen(expanded ? null : g.key)} className="flex min-w-0 flex-1 items-center gap-4 text-left">
                    <span className="min-w-0 flex-1">
                      <span className="flex items-center gap-2"><span className="text-[14px] font-medium">{g.name}</span><RiskTag risk={g.risk} /></span>
                      <span className="block truncate text-muted">{g.detail}</span>
                    </span>
                    <span className="num shrink-0 text-[14px] font-medium">{bytes(g.size)}</span>
                    <ChevronDown size={15} aria-hidden className={`shrink-0 text-muted transition ${expanded ? "rotate-180" : ""}`} />
                  </button>
                </div>
                {expanded && (
                  <div className="border-t border-line bg-bg px-5 py-2.5">
                    <p className="pb-1.5 text-[12px] text-muted">
                      {plural(g.items.length, "item")}. {!g.method ? "Shown only, can't be selected." : /^(Direct|Move|Empty)/.test(g.method) ? `${g.method}.` : <>Uses <code className="text-ink">{g.method}</code>.</>}
                    </p>
                    {g.items.slice(0, 100).map((i) => (
                      <div key={i.path} className="flex items-center gap-3 py-1">
                        <input type="checkbox" aria-label={`Select ${i.path}`} disabled={!g.method} checked={picked.has(i.path)} onChange={(e) => toggle([i], e.target.checked)} />
                        <span className="path min-w-0 flex-1" title={i.path}>{homePath(i.path)}</span>
                        <span className="num w-20 shrink-0 text-right text-muted">{age(i.ageDays)}</span>
                        <span className="num w-16 shrink-0 text-right">{bytes(i.size)}</span>
                        <button type="button" aria-label={`Show ${i.path} in Finder`} onClick={() => void reveal(i.id).catch(() => {})} className="text-muted hover:text-ink">Show</button>
                      </div>
                    ))}
                    {g.items.length > 100 && <p className="py-1 text-muted">and {plural(g.items.length - 100, "smaller item")}</p>}
                  </div>
                )}
              </div>
            );
          })}
        </Card>
      )}
      {t.later && <div className="mt-4"><Notice>{t.later}</Notice></div>}
      {review && <Review picked={chosen} onClose={() => setReview(false)} />}
    </Page>
  );
}
