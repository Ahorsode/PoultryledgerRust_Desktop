import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import Root from "./Root";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { watchErrors } from "./lib/errors";
import "./index.css";

watchErrors();

const root = document.getElementById("root");
if (!root) throw new Error("#root is missing from index.html");

createRoot(root).render(
  <StrictMode>
    <ErrorBoundary>
      <Root />
    </ErrorBoundary>
  </StrictMode>,
);
