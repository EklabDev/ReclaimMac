import { ChevronRight } from "lucide-react";
import type { Scope, Summary, Tick, Volume } from "../api";
import type { Screen } from "../App";
import { AccessNotice } from "../components/Access";
import { Button, Card, Page, Segmented } from "../components/ui";
import { bytes, count, plural } from "../format";

export function Overview({ volume, scan, tick, error, scope, setScope, stale, onScan, onCancel, go }: {
  volume: Volume | null; stale: boolean; scan: Summary | null; tick: Tick | null; error: string | null;
  scope: Scope; setScope: (s: Scope) => void; onScan: () => void; onCancel: () => void; go: (s: Screen) => void;
}) {
  const found = (area: string) => scan?.groups.filter((g) => g.area === area).reduce((s, g) => s + g.size, 0) ?? 0;
  const areas = [
    { screen: "developer", name: "Developer", text: "Build folders, package caches, simulators, containers", size: found("developer") },
    { screen: "system", name: "System", text: "Caches, logs, temporary files, mail and backups", size: found("system") },
    { screen: "files", name: "Files", text: "Large and old files, downloads, installers, duplicates", size: found("files") },
  ] as const;
  const flagged = areas.reduce((s, a) => s + a.size, 0);
  const pct = (n: number) => `${volume ? (n / volume.total) * 100 : 0}%`;
  const used = volume ? volume.total - volume.free : 0;

  return (
    <Page title="Overview" actions={<>
      <Segmented label="Where to scan" value={scope} disabled={!!tick} onChange={setScope} options={[["home", "Home folder"], ["disk", "Whole disk"]]} />
      {tick ? <Button onClick={onCancel}>Stop</Button> : <Button primary onClick={onScan}>{scan ? "Scan again" : "Scan"}</Button>}
    </>}>
      <section className="pt-4 pb-9">
        <p className="flex items-baseline gap-2.5">
          <span className="num text-[52px] leading-none font-semibold tracking-[-0.035em]">{volume ? bytes(volume.free) : "–"}</span>
          <span className="text-[15px] text-muted">free of {volume ? bytes(volume.total) : "–"}</span>
        </p>
        <div className="mt-6 flex h-4 gap-0.5 overflow-hidden rounded-md bg-raise" role="img"
          aria-label={`${bytes(used)} used, of which ${bytes(flagged)} was recognised`}>
          <div className="bg-used transition-[width] duration-500" style={{ width: pct(Math.max(used - flagged, 0)) }} />
          <div className="bg-accent transition-[width] duration-500" style={{ width: pct(flagged) }} />
        </div>
        <div className="mt-2.5 flex gap-5 text-[12px] text-muted">
          <Key color="var(--used)">Used</Key>
          {scan && <Key color="var(--accent)">Found to review, <span className="num">{bytes(flagged)}</span></Key>}
          <Key color="var(--raise)">Free</Key>
        </div>
      </section>

      <div className="mb-3 min-h-5 text-muted" aria-live="polite">
        {error ? <span className="text-note">{error}</span>
          : tick ? <span className="num">Scanning… {count(tick.files)} files, {bytes(tick.bytes)}</span>
          : stale ? "You've cleaned up since this scan. Scan again to update the figures and the map."
          : scan ? <>Scanned {count(scan.files)} files.{scan.denied > 0 && ` ${plural(scan.denied, "folder")} couldn't be read, so totals may be low.`}</>
          : "Scan to see what's using space. Nothing is removed until you review it."}
      </div>

      <AccessNotice />
      <Card className="divide-y divide-line">
        {areas.map((a) => (
          <Row key={a.screen} {...a} value={!scan ? "" : a.size ? bytes(a.size) : "None"} onClick={() => go(a.screen)} />
        ))}
        <Row name="Apps" text="Uninstall with stored data, leftovers, startup items" value="" onClick={() => go("apps")} />
        <Row name="Photos" text="Similar shots, screenshots, large videos" value="" onClick={() => go("photos")} />
      </Card>
    </Page>
  );
}

const Key = ({ color, children }: { color: string; children: React.ReactNode }) => (
  <span className="flex items-center gap-1.5"><i className="size-2.5 rounded-[3px]" style={{ background: color }} />{children}</span>
);

const Row = ({ name, text, value, onClick }: { name: string; text: string; value: string; onClick: () => void }) => (
  <button type="button" onClick={onClick} className="flex w-full items-center gap-4 px-5 py-3 text-left transition hover:bg-raise focus-visible:-outline-offset-2">
    <span className="w-24 shrink-0 text-[14px] font-medium">{name}</span>
    <span className="min-w-0 flex-1 truncate text-muted">{text}</span>
    <span className={`num shrink-0 ${value === "None" ? "text-muted" : "text-[14px] font-medium"}`}>{value}</span>
    <ChevronRight size={15} className="shrink-0 text-muted" aria-hidden />
  </button>
);
