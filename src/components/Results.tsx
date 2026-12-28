import type { Report } from "../api";
import { bytes, homePath, plural } from "../format";

/** What a clean-up did, including everything it didn't do and why. */
export function Results({ report, titleId }: { report: Report; titleId?: string }) {
  const by = (s: string) => report.results.filter((r) => r.status === s);
  const [done, skipped, failed] = [by("done"), by("skipped"), by("failed")];
  const place = report.results.some((r) => r.method === "Move to Recently Deleted") ? "Recently Deleted" : "Trash";
  const title = done.length === 0 ? "Nothing was removed" : report.freed > 0 ? `${bytes(report.freed)} freed` : report.trashed > 0 ? `${bytes(report.trashed)} moved to ${place}` : "Finished";
  return (
    <>
      <h2 id={titleId} className="num text-[17px] font-semibold">{title}</h2>
      <p className="mt-1 text-muted">
        {[done.length && `${plural(done.length, "item")} cleaned`, skipped.length && `${skipped.length} skipped`, failed.length && `${failed.length} failed`].filter(Boolean).join(", ")}.
        {report.freed > 0 && " Measured from free space, so other apps can shift it slightly."}
        {report.freed > 0 && report.trashed > 0 && ` ${bytes(report.trashed)} is waiting in ${place}.`}
      </p>
      <ul className="mt-4 max-h-72 divide-y divide-line overflow-y-auto border-y border-line">
        {[...failed, ...skipped, ...done].map((r) => (
          <li key={r.key} className="py-2">
            <p className="flex justify-between gap-4"><span className="path min-w-0">{homePath(r.label)}</span>
              <span className={`shrink-0 ${r.status === "done" ? "text-accent" : r.status === "failed" ? "text-note" : "text-muted"}`}>{{ done: "Done", skipped: "Skipped", failed: "Failed" }[r.status]}</span></p>
            <p className="path text-[12px] text-muted" title={r.detail}>{r.group}{r.detail && `: ${r.detail}`}</p>
          </li>
        ))}
      </ul>
    </>
  );
}
