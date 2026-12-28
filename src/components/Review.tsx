import { useEffect, useRef, useState } from "react";
import { prepareClean, runClean, stopClean, type Group, type Report, type Step } from "../api";
import { bytes, homePath, plural } from "../format";
import { Results } from "./Results";
import { Button } from "./ui";

export type Picked = { group: Group; size: number; count: number; keys: string[] };

const isCommand = (m: string) => !/^(Direct|Move|Empty|Share)/.test(m);

const gentle = (m: string) => /^(Move|Share)/.test(m);

export function Review({ picked, share = false, onClose, onDone }: { picked: Picked[]; share?: boolean; onClose: () => void; onDone: (r: Report) => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [steps, setSteps] = useState<Step[] | null>(null);
  const [at, setAt] = useState<number | null>(null);
  const [stopping, setStopping] = useState(false);
  const [report, setReport] = useState<Report | null>(null);
  const [error, setError] = useState("");
  const running = at !== null && !report;

  useEffect(() => {
    ref.current?.showModal();
    prepareClean(picked.flatMap((p) => p.keys), share).then(setSteps, (e) => setError(String(e)));
    // The sheet is mounted fresh for each review.
  }, []);

  const total = picked.reduce((s, p) => s + p.size, 0);
  const onlyTrash = picked.every((p) => p.group.method.startsWith("Move"));
  const personal = picked.filter((p) => p.group.risk === "personal" && !gentle(p.group.method));
  const run = async () => {
    setAt(0);
    try { const r = await runClean(setAt); setReport(r); onDone(r); }
    catch (e) { setError(String(e)); setAt(null); }
  };

  return (
    <dialog ref={ref} onClose={onClose} onCancel={(e) => running && e.preventDefault()} aria-labelledby="review"
      className="m-auto w-[540px] rounded-2xl border border-line bg-surface p-6 text-ink shadow-2xl">
      {report ? <Results report={report} titleId="review" /> : running ? <>
        <h2 id="review" className="text-[17px] font-semibold">{stopping ? "Stopping after this one…" : "Reclaiming…"}</h2>
        <p className="path mt-1 text-muted" aria-live="polite">{steps?.[at] && `${steps[at].group}: ${homePath(steps[at].label)}`}</p>
        <div role="progressbar" aria-label="Progress" aria-valuemin={0} aria-valuemax={steps?.length} aria-valuenow={at} className="my-5 h-2 overflow-hidden rounded-full bg-raise">
          <div className="h-full bg-accent transition-[width] duration-300" style={{ width: `${((at + 0.5) / (steps?.length || 1)) * 100}%` }} />
        </div>
        <p className="num text-muted">{at + 1} of {steps?.length}. Some tools take a few minutes.</p>
      </> : <>
        <h2 id="review" className="text-[17px] font-semibold">{share ? `Share storage for ${plural(picked.reduce((s, p) => s + p.count, 0), "file")}?` : onlyTrash ? `${picked[0].group.method.replace("Move to", `Move ${bytes(total)} to`)}?` : `Reclaim up to ${bytes(total)}?`}</h2>
        <p className="mt-1 text-muted">{share ? "Every file stays where it is. Identical content is stored once, which frees the space now."
          : picked.some((p) => p.group.key.startsWith("lib")) ? "macOS will ask you to confirm. With iCloud Photos on, these disappear from all your devices. You can restore them for up to 30 days."
          : onlyTrash ? "Space comes back when you empty Trash." : `${picked.some((p) => isCommand(p.group.method)) ? "Tools keep what's still needed, so the real figure is often smaller. " : ""}Anything in use is skipped.`}</p>
        <ul className="my-5 max-h-72 divide-y divide-line overflow-y-auto border-y border-line">
          {picked.map(({ group: g, size, count }) => (
            <li key={g.key} className="flex items-baseline justify-between gap-4 py-2.5">
              <div className="min-w-0">
                <p>{g.name}{count > 1 && <span className="num text-muted">, {plural(count, "item")}</span>}</p>
                {count === 1 && steps && <p className="path text-[12px]">{homePath(steps.find((s) => s.group === g.name)?.label ?? "")}</p>}
                <p className="text-[12px] text-muted">
                  {isCommand(g.method) ? <>Runs <code className="text-ink">{g.method}</code></> : g.method}
                  {gentle(g.method) ? "" : ", permanent"}
                </p>
              </div>
              <span className="num shrink-0">{bytes(size)}</span>
            </li>
          ))}
        </ul>
        {personal.length > 0 && <p className="text-note">{personal.map((p) => p.group.name).join(" and ")} may hold things you can't get back. Check these before you continue.</p>}
        {error && <p role="alert" className="text-note">{error}</p>}
      </>}
      <div className="mt-5 flex justify-end gap-2">
        {report ? <Button primary onClick={() => ref.current?.close()}>Done</Button>
          : running ? <Button disabled={stopping} onClick={() => { setStopping(true); void stopClean(); }}>Stop</Button>
          : <>
            <Button autoFocus onClick={() => ref.current?.close()}>Cancel</Button>
            <Button primary disabled={!steps || !!error} onClick={run}>{share ? "Share storage" : picked.some((p) => p.group.key === "app") ? "Uninstall" : onlyTrash ? picked[0].group.method : "Reclaim"}</Button>
          </>}
      </div>
    </dialog>
  );
}
