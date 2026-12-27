/* @refresh reload */
import { render } from "solid-js/web";
import App from "./App";
import { applyTheme } from "./lib/prefs";
import "./styles/tokens.css";
import "./styles/base.css";

// Before first render, so the saved theme never flashes the wrong colours.
applyTheme();

const root = document.getElementById("root");
if (!root) throw new Error("#root missing from index.html");
// The UI is an app screen running in a WebView; switch off what would give
// that away. CSS covers selection and callouts; these cover the rest.
const editable = (t: EventTarget | null) =>
  t instanceof HTMLElement && t.closest("input, textarea, [contenteditable='true']") !== null;
// Long press: no browser menu (copy link, open in tab), except while typing.
document.addEventListener("contextmenu", (e) => {
  if (!editable(e.target)) e.preventDefault();
});
// No dragging text, links or pictures around as if on a page.
document.addEventListener("dragstart", (e) => e.preventDefault());
// Pinch zoom, should the WebView ignore the viewport tag.
document.addEventListener(
  "touchmove",
  (e) => {
    if (e.touches.length > 1) e.preventDefault();
  },
  { passive: false },
);
// Ctrl + wheel or Ctrl + plus/minus with a hardware keyboard or DeX.
document.addEventListener("wheel", (e) => e.ctrlKey && e.preventDefault(), { passive: false });
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && ["+", "-", "=", "0"].includes(e.key)) e.preventDefault();
});

render(() => <App />, root);
