import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import {
  applyThemeToDocument,
  readPersistedThemeMode,
} from "./hooks/useThemeSync";
import "./index.css";

applyThemeToDocument(readPersistedThemeMode());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
