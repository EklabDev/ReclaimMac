import type { Part } from "../api";
import type { Screen } from "../App";
import { Card } from "../components/ui";
import { bytes } from "../format";

export function SystemData({ parts, go }: { parts: Part[]; go: (s: Screen, at?: number[]) => void }) {
  if (!parts.length) return null;
  const max = parts[0].size;
  return (
    <section className="mt-8">
      <h2 className="text-[15px] font-semibold">What's in System Data</h2>
      <p className="mt-0.5 mb-3 text-muted">macOS puts anything it can't categorise under this label. Apple doesn't publish the sum, so this won't match System Settings exactly.</p>
      <Card className="divide-y divide-line">
        {parts.map((p) => (
          <div key={p.name} className="flex items-center gap-4 px-5 py-2.5">
            <span className="min-w-0 flex-1"><span className="block">{p.name}</span><span className="block truncate text-[12px] text-muted">{p.detail}</span></span>
            <span className="h-1.5 w-32 shrink-0"><i className="block h-full min-w-px rounded-full bg-accent" style={{ width: `${(p.size / max) * 100}%` }} /></span>
            <span className="num w-16 shrink-0 text-right">{bytes(p.size)}</span>
            <span className="w-12 shrink-0 text-right">{p.screen && <button type="button" onClick={() => go(p.screen as Screen, p.id ?? [])} className="text-accent hover:underline" aria-label={`Open ${p.name}`}>Open</button>}</span>
          </div>
        ))}
      </Card>
      {!parts.some((p) => p.name === "Unaccounted") && <p className="mt-2 text-[12px] text-muted">Scan the whole disk to include parts outside your home folder.</p>}
    </section>
  );
}
