import { ChevronRight } from "lucide-react";
import { useEffect, useState } from "react";
import { getView, reveal, type View } from "../api";
import { Treemap } from "../components/Treemap";
import { Button, Card, Page, Segmented } from "../components/ui";
import { age, AGES, ageStep, bytes, homePath, plural } from "../format";

export function StorageMap({ stale, start }: { stale: boolean; start: number[] }) {
  const [trail, setTrail] = useState<View[]>([]);
  const [focus, setFocus] = useState<View | null>(null);
  const [mode, setMode] = useState<"map" | "list">("map");
  const [error, setError] = useState("");
  const here = trail.at(-1);

  const open = async (id: number[], keep: View[]) => {
    try { const v = await getView(id); setTrail([...keep, v]); setFocus(null); setError(""); }
    catch (e) { setError(String(e)); }
  };
  useEffect(() => {
    // Every folder on the way down joins the trail.
    Promise.all([...start.keys(), start.length].map((n) => getView(start.slice(0, n)))).then(setTrail, (e) => setError(String(e)));
  }, []);

  // A block two levels down opens directly; its parent joins the trail so Back works.
  const zoom = async (v: View) => {
    if (!here || v.id.length <= here.id.length) return;
    const parent = here.children.find((c) => c.kind === "folder" && c.id.length < v.id.length && c.id.every((n, i) => n === v.id[i]));
    await open(v.id, parent ? [...trail, parent] : trail);
  };
  const show = async (v: View) => { try { await reveal(v.id); setError(""); } catch (e) { setError(String(e)); } };
  if (!here) return <Page title="Storage map"><p className="text-muted">{error}</p></Page>;
  const info = focus ?? here;

  return (
    <Page title="Storage map" sub={stale ? "This map is from before your last clean-up. Scan again to update it." : "Block size shows space used. Colour shows age."} actions={
      <Segmented label="View as" value={mode} onChange={setMode} options={[["map", "Map"], ["list", "List"]]} />
    }>
      <div className="flex h-full min-h-80 flex-col gap-3">
        <nav aria-label="Folder" className="flex items-center gap-1 overflow-hidden">
          {trail.map((v, i) => (
            <span key={v.id.join() || "root"} className="flex min-w-0 items-center gap-1">
              {i > 0 && <ChevronRight size={13} className="shrink-0 text-muted" aria-hidden />}
              <button type="button" disabled={i === trail.length - 1} onClick={() => open(v.id, trail.slice(0, i))}
                className="truncate rounded px-1 text-muted hover:text-ink disabled:font-medium disabled:text-ink">{i === 0 ? homePath(v.path).replace(/^~$/, "Home").replace(/^\/$/, "Startup disk") : v.name}</button>
            </span>
          ))}
          <span className="num ml-auto shrink-0 text-muted">{bytes(here.size)}</span>
        </nav>

        <div className="min-h-0 flex-1">
          {here.children.length === 0 ? <p className="grid h-full place-content-center text-muted">Nothing to show in this folder.</p>
            : mode === "map" ? <Treemap view={here} onOpen={zoom} onFocus={(v) => v && setFocus(v)} />
            : <List view={here} onOpen={zoom} onReveal={show} />}
        </div>

        <div className="flex h-10 shrink-0 items-center gap-4">
          <div className="min-w-0 flex-1">
            {error ? <p className="text-note">{error}</p> : <>
              <p className="path">{homePath(info.path)}{info.kind === "rest" && ", smaller items"}</p>
              <p className="num text-[12px] text-muted">{bytes(info.size)}, {plural(info.files, "file")}, average age {age(info.ageDays)}</p>
            </>}
          </div>
          <Button onClick={() => show(info)}>Show in Finder</Button>
        </div>
        {mode === "map" && (
          <div className="flex flex-wrap gap-x-4 gap-y-1 text-[12px] text-muted">
            <span>Last changed</span>
            {AGES.map((a, i) => <span key={a} className="flex items-center gap-1.5"><i className="size-2.5 rounded-[3px]" style={{ background: `var(--a${i})` }} />{a}</span>)}
          </div>
        )}
      </div>
    </Page>
  );
}

function List({ view, onOpen, onReveal }: { view: View; onOpen: (v: View) => void; onReveal: (v: View) => void }) {
  const [by, setBy] = useState<"size" | "name" | "ageDays">("size");
  const rows = [...view.children].sort((a, b) => (by === "name" ? a.name.localeCompare(b.name) : (b[by] ?? 0) - (a[by] ?? 0)));
  const head = (key: typeof by, text: string, cls = "") => (
    <th aria-sort={by === key ? (key === "name" ? "ascending" : "descending") : "none"} className={`px-4 py-2 font-normal ${cls}`}>
      <button type="button" onClick={() => setBy(key)} className={by === key ? "text-ink" : "hover:text-ink"}>{text}</button>
    </th>
  );
  return (
    <Card className="max-h-full overflow-y-auto!">
      <table className="w-full table-fixed text-left">
        <thead className="sticky top-0 bg-surface text-[12px] text-muted">
          <tr>{head("name", "Name")}{head("size", "Size", "w-52")}{head("ageDays", "Average age", "w-32")}<th className="w-20" /></tr>
        </thead>
        <tbody className="divide-y divide-line">
          {rows.map((v) => (
            <tr key={v.kind + v.id.join()} className="hover:bg-raise">
              <td className="truncate px-4 py-2">
                {v.kind === "folder" ? <button type="button" onClick={() => onOpen(v)} className="hover:text-accent">{v.name}</button> : <span className={v.kind === "rest" ? "text-muted" : ""}>{v.name}</span>}
              </td>
              <td className="px-4 py-2">
                <span className="flex items-center gap-3"><span className="num w-16 shrink-0">{bytes(v.size)}</span>
                  <span className="h-1.5 flex-1"><i className="block h-full min-w-px rounded-full bg-accent" style={{ width: `${(v.size / view.size) * 100}%` }} /></span></span>
              </td>
              <td className="num px-4 py-2"><span className="flex items-center gap-2"><i className="size-2.5 rounded-[3px]" style={{ background: `var(--a${ageStep(v.ageDays)})` }} />{age(v.ageDays)}</span></td>
              <td className="px-4 py-2 text-right"><button type="button" aria-label={`Show ${v.name} in Finder`} onClick={() => onReveal(v)} className="text-muted hover:text-ink">Show</button></td>
            </tr>
          ))}
        </tbody>
      </table>
    </Card>
  );
}
