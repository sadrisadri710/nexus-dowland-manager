import React from "react";
import { installLockdown } from "./lib/lockdown";
installLockdown();
import { initUiConfig } from "./lib/uiConfig";
void initUiConfig();
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
