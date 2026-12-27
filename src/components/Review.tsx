import { useEffect, useRef } from "react";
import type { Group } from "../api";
import { bytes } from "../format";
import { Button } from "./ui";

export type Picked = { group: Group; size: number; count: number };

export function Review({ picked, onClose }: { picked: Picked[]; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  const total = picked.reduce((s, p) => s + p.size, 0);
  return (
    <dialog ref={ref} onClose={onClose} aria-labelledby="review" className="m-auto w-[520px] rounded-2xl border border-line bg-surface p-6 text-ink shadow-2xl">
      <h2 id="review" className="text-[17px] font-semibold">Reclaim up to {bytes(total)}?</h2>
      <p className="mt-1 text-muted">Shared files can make the real figure smaller. You'll see the measured result afterwards.</p>
      <ul className="my-5 max-h-72 divide-y divide-line overflow-y-auto border-y border-line">
        {picked.map(({ group: g, size }) => (
          <li key={g.key} className="flex items-baseline justify-between gap-4 py-2.5">
            <div className="min-w-0">
              <p>{g.name}</p>
              <p className="text-[12px] text-muted">
                {/^(Direct|Move|Empty)/.test(g.method) ? g.method : <>Runs <code className="text-ink">{g.method}</code></>}
                {g.method === "Move to Trash" ? "" : " · permanent"}
              </p>
            </div>
            <span className="num shrink-0">{bytes(size)}</span>
          </li>
        ))}
      </ul>
      <p className="text-note">Design preview: this build can't delete anything. Cleaning arrives in phase 2.</p>
      <div className="mt-5 flex justify-end gap-2">
        <Button onClick={() => ref.current?.close()}>Cancel</Button>
        <Button primary disabled>Reclaim {bytes(total)}</Button>
      </div>
    </dialog>
  );
}
