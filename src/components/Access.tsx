import { useEffect, useState } from "react";
import { hasFullDiskAccess, openSettings } from "../api";
import { Button } from "./ui";

/** Asks for Full Disk Access only while it's missing. Checks again when the window regains focus. */
export function AccessNotice() {
  const [ok, setOk] = useState(true);
  useEffect(() => {
    const check = () => void hasFullDiskAccess().then(setOk, () => {});
    check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);
  if (ok) return null;
  return (
    <div className="mb-4 flex items-center justify-between gap-6 rounded-xl bg-raise px-5 py-3">
      <div>
        <p className="font-medium">Mail, backups and Trash can't be read yet</p>
        <p className="text-muted">Turn on Full Disk Access for ReclaimMac in System Settings, then reopen the app. It works without this, but totals will be low.</p>
      </div>
      <Button onClick={() => void openSettings("disk")}>Open Settings</Button>
    </div>
  );
}
