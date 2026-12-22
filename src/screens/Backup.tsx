import { back } from "../lib/nav";
import { prefs, setPref } from "../lib/prefs";
import { showError } from "../lib/store";
import Icon from "../components/Icon";
import Toggle from "../components/Toggle";

// Page only. Saving and restoring need an Android file picker (own Kotlin
// code, planned); until then the actions say so instead of pretending to work.
export default function Backup() {
  const notYet = () => showError("Backup is not built yet");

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
          <button type="button" class="setting" onClick={notYet}>
            <div>
              <span class="setting-title">Save a backup file</span>
              <span class="setting-sub">All potlis and links in one file</span>
            </div>
          </button>
        </li>
        <li>
          <button type="button" class="setting" onClick={notYet}>
            <div>
              <span class="setting-title">Restore from a file</span>
              <span class="setting-sub">Replaces everything in Potli now</span>
            </div>
          </button>
        </li>
        <li class="setting">
          <div>
            <span class="setting-title">Include pictures</span>
            <span class="setting-sub">Makes the file bigger</span>
          </div>
          <Toggle
            label="Include pictures"
            checked={prefs().backupPictures}
            onChange={(v) => setPref("backupPictures", v)}
          />
        </li>
      </ul>

      <p class="footnote">
        Backup files are not encrypted. Anyone who has the file can read your links.
      </p>
    </main>
  );
}
