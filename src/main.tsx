import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { installDevBridge } from "./lib/api";
import "./styles/app.css";

installDevBridge();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
