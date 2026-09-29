import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

// Desktop app: no browser menu (Back, Refresh, Print). Text fields and selected text keep it for copy and paste.
if ("__TAURI_INTERNALS__" in window)
  addEventListener("contextmenu", (e) => {
    if (!(e.target as HTMLElement).closest("input, textarea") && !getSelection()?.toString()) e.preventDefault();
  });

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
