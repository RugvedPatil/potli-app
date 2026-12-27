import { createSignal } from "solid-js";
import { exportBackup, restoreBackup } from "../lib/api";
import { back } from "../lib/nav";
import { run, showNotice } from "../lib/store";
import { forgetThumbs } from "../lib/thumbs";
import ConfirmButton from "../components/ConfirmButton";
import Icon from "../components/Icon";

// A JSON file for now, to ease development; a custom format comes later.
// Pictures are left out: Link previews can fetch them again.
export default function Backup() {
  const [busy, setBusy] = createSignal(false);

  const save = async () => {
    if (busy()) return;
    setBusy(true);
    const day = new Date().toISOString().slice(0, 10);
    const saved = await run(() => exportBackup(`potli-backup-${day}.json`));
    setBusy(false);
    if (saved) showNotice("Backup saved");
  };

  const restore = async () => {
    if (busy()) return;
    setBusy(true);
    const summary = await run(restoreBackup);
    setBusy(false);
    if (!summary) return;
    forgetThumbs();
    const links = summary.links === 1 ? "1 link" : `${summary.links} links`;
    const potlis = summary.potlis === 1 ? "1 potli" : `${summary.potlis} potlis`;
    showNotice(`Restored ${potlis} and ${links}`);
  };

  return (
    <main class="screen">
      <header class="top-bar">
        <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
          <Icon name="back" />
        </button>
      </header>

      <h1 class="display">Backup and restore</h1>
      <hr class="rule" />

      <ul class="settings">
        <li>
          <button type="button" class="setting" disabled={busy()} onClick={() => void save()}>
            <div>
              <span class="setting-title">Save a backup file</span>
              <span class="setting-sub">All potlis, groups and links in one file</span>
            </div>
          </button>
        </li>
        <li>
          <ConfirmButton
            class="setting danger-row"
            confirm={
              <div>
                <span class="setting-title">Tap again to replace everything</span>
                <span class="setting-sub">You will pick the file next</span>
              </div>
            }
            onConfirm={() => void restore()}
          >
            <div>
              <span class="setting-title">Restore from a file</span>
              <span class="setting-sub">Replaces everything in Potli now</span>
            </div>
          </ConfirmButton>
        </li>
      </ul>

      <p class="footnote">
        Pictures are not in the backup; fetch them again from Link previews. Backup files are not
        encrypted. Anyone who has the file can read your links.
      </p>
    </main>
  );
}
