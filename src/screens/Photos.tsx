import { useState } from "react";
import { findPhotos, openSettings, type Group, type Item } from "../api";
import { Review } from "../components/Review";
import { Search } from "../components/Search";
import { Thumb } from "../components/Thumb";
import { Button, Page, Segmented } from "../components/ui";
import { bytes, plural } from "../format";
import { choose, toggler } from "./Cleanup";
import { setsOf, type Found } from "./Files";

const PAGE = 60;

export function Photos({ found, setFound, onCleaned }: Found) {
  const [from, setFrom] = useState<"folders" | "library">("folders");
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [review, setReview] = useState(false);
  const groups = found[from];
  const toggle = toggler(setPicked);
  const chosen = choose(groups ?? [], picked);
  const count = chosen.reduce((s, c) => s + c.count, 0);
  const library = from === "library";

  return (
    <Page title="Photos" sub="Compare close matches and keep the best one." actions={
      <Segmented label="Where to look" value={from} onChange={(v) => { setFrom(v); setPicked(new Set()); }} options={[["folders", "Folders"], ["library", "Photos library"]]} />
    } footer={!!groups?.length && <>
      <span className="num text-muted">{count ? <><b className="text-[15px] font-semibold text-ink">{bytes(chosen.reduce((s, c) => s + c.size, 0))}</b> in {plural(count, "photo")}</> : "Nothing selected"}</span>
      <Button primary disabled={!count} onClick={() => setReview(true)}>Review</Button>
    </>}>
      <Search key={from} found={groups} start={(t) => findPhotos(library, t)} onFound={(g) => setFound((f) => ({ ...f, [from]: g }))} label={library ? "Open Photos library" : "Look in folders"}
        title={library ? "Look in your Photos library" : "Look for similar photos"} none="No similar photos, screenshots or large videos found"
        text={library ? "macOS asks for your permission first. Pictures stay on this Mac, and ones only in iCloud aren't downloaded." : "Checks pictures and videos in your home folder. Nothing is selected for you."}
        onDenied={library ? () => void openSettings("photos") : undefined}>
        <div className="grid gap-9">{groups?.map((g) => <Section key={g.key} group={g} picked={picked} toggle={toggle} />)}</div>
      </Search>
      {review && <Review picked={chosen} onClose={() => setReview(false)} onDone={(r) => { setPicked(new Set()); onCleaned(r); }} />}
    </Page>
  );
}

function Section({ group: g, picked, toggle }: { group: Group; picked: Set<string>; toggle: (i: Item[], on: boolean) => void }) {
  const [shown, setShown] = useState(PAGE);
  const sets = g.items[0]?.set ? setsOf(g.items) : null;
  const tile = (i: Item) => (
    <label key={i.key} className="block min-w-0">
      <span className="relative block">
        <Thumb id={i.key} alt={i.label ?? ""} />
        <input type="checkbox" className="absolute top-2.5 right-2.5" aria-label={`Select ${i.label}`} checked={picked.has(i.key)} onChange={(e) => toggle([i], e.target.checked)} />
      </span>
      <span className="mt-1.5 flex justify-between gap-2 text-[12px]"><span className="truncate" title={i.path}>{i.label}</span><span className="num shrink-0 text-muted">{bytes(i.size)}</span></span>
      {i.note && <span className={`block truncate text-[12px] ${i.note.startsWith("Best") ? "text-accent" : "text-muted"}`}>{i.note}</span>}
    </label>
  );
  const list = sets ?? g.items;
  return (
    <section>
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="text-[15px] font-semibold">{g.name} <span className="num font-normal text-muted">{sets ? plural(sets.length, "set") : g.items.length}</span></h2>
        {sets ? <button type="button" className="text-accent hover:underline" onClick={() => toggle(sets.flatMap((s) => s.slice(1)), true)}>Select all but the best</button>
          : <button type="button" className="text-accent hover:underline" onClick={() => toggle(g.items, true)}>Select all</button>}
      </div>
      {sets ? <div className="grid gap-6">{sets.slice(0, shown).map((s) => <div key={s[0].set} className="grid grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-3">{s.map(tile)}</div>)}</div>
        : <div className="grid grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-3">{g.items.slice(0, shown).map(tile)}</div>}
      {list.length > shown && <div className="mt-4"><Button onClick={() => setShown(shown + PAGE)}>Show more</Button></div>}
    </section>
  );
}
