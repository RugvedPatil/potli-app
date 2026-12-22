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
render(() => <App />, root);
