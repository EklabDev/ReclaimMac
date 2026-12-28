import { useState, type ReactNode } from "react";
import { cancelScan, type Group, type Tick } from "../api";
import { bytes, count } from "../format";
import { Button, Empty } from "./ui";

/** Runs a search that takes a while, and shows its results once there are any. */
export function Search({ found, start, onFound, title, text, label, none, onDenied, children }: {
  found: Group[] | undefined; start: (onTick: (t: Tick) => void) => Promise<Group[]>; onFound: (g: Group[]) => void;
  title: string; text: string; label: string; none: string; onDenied?: () => void; children: ReactNode;
}) {
  const [tick, setTick] = useState<Tick | null>(null);
  const [error, setError] = useState("");
  const run = async () => {
    setError("");
    setTick({ files: 0, bytes: 0 });
    try { onFound(await start(setTick)); } catch (e) { if (String(e) !== "cancelled") setError(String(e)); }
    setTick(null);
  };
  if (tick) return <Empty title="Looking…" action={<Button onClick={() => void cancelScan()}>Stop</Button>}><span className="num">{count(tick.files)} files, {bytes(tick.bytes)} compared</span><br />If macOS asks for access, this continues once you answer.</Empty>;
  if (!found) return (
    <Empty title={error || title} action={<div className="flex gap-2">
      {error && onDenied && <Button onClick={onDenied}>Open Settings</Button>}<Button primary onClick={run}>{label}</Button></div>}>{text}</Empty>
  );
  if (!found.some((g) => g.items.length)) return <Empty title={none} action={<Button onClick={run}>Look again</Button>} />;
  return children;
}
