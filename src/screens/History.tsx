import { useEffect, useState } from "react";
import { getHistory, type Report } from "../api";
import { Results } from "../components/Results";
import { Card, Empty, Page } from "../components/ui";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function History() {
  const [past, setPast] = useState<Report[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => { getHistory().then(setPast, (e) => setError(String(e))); }, []);
  return (
    <Page title="History" sub="Everything ReclaimMac has removed, skipped or failed to remove.">
      {error ? <p className="text-note">{error}</p> : past?.length === 0 ? <Empty title="No clean-ups yet">Each clean-up is recorded here, on this Mac only.</Empty> : (
        <div className="grid gap-5">
          {past?.map((r, i) => (
            <section key={i}>
              <p className="mb-2 text-muted">{when.format(r.at * 1000)}</p>
              <Card className="px-5 py-4"><Results report={r} /></Card>
            </section>
          ))}
        </div>
      )}
    </Page>
  );
}
