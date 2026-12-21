import "@fontsource/geist-sans/400.css";
import "@fontsource/geist-sans/500.css";
import "@fontsource/geist-sans/600.css";
import "@fontsource/geist-mono/400.css";
import "@fontsource/geist-mono/500.css";

import React from "react";
import ReactDOM from "react-dom/client";
import { MotionConfig } from "framer-motion";
import "./index.css";
import { ThemeProvider } from "./lib/theme";
import { AppStoreProvider } from "./lib/app-store";
import { DaemonStoreProvider } from "./lib/daemon-store";
import App from "./App";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <MotionConfig reducedMotion="user">
      <ThemeProvider>
        <AppStoreProvider>
          <DaemonStoreProvider>
            <App />
          </DaemonStoreProvider>
        </AppStoreProvider>
      </ThemeProvider>
    </MotionConfig>
  </React.StrictMode>
);
