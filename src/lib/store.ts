// App-wide state kept deliberately small: a data revision and the last error.
// Screens read data with createResource keyed on `revision()`, so any write
// made through `run` refreshes every visible list without manual wiring.
import { createSignal } from "solid-js";
import { errorMessage } from "./api";

const [revision, setRevision] = createSignal(0);
const [error, setError] = createSignal("");
const [notice, setNotice] = createSignal("");

export { revision, error, notice };

let noticeTimer: ReturnType<typeof setTimeout> | undefined;

/** A short confirmation, such as "Copied". */
export function showNotice(message: string) {
  clearTimeout(noticeTimer);
  setNotice(message);
  noticeTimer = setTimeout(() => setNotice(""), 2500);
}

let clearTimer: ReturnType<typeof setTimeout> | undefined;

export function showError(message: string) {
  clearTimeout(clearTimer);
  setError(message);
  clearTimer = setTimeout(() => setError(""), 4000);
}

export function dismissError() {
  clearTimeout(clearTimer);
  setError("");
}

/** Runs a write, refreshes data on success, surfaces the error on failure. */
export async function run<T>(action: () => Promise<T>): Promise<T | undefined> {
  try {
    const result = await action();
    setRevision((r) => r + 1);
    return result;
  } catch (e) {
    showError(errorMessage(e));
    return undefined;
  }
}
