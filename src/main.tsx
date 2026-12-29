import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { isMac } from "./lib/platform";
import "./index.css";

// The styles read it too
document.documentElement.dataset.platform = isMac ? "mac" : "windows";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
