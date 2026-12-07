import { createRoot } from "react-dom/client";
import "./index.css";
import App from "./App";

// No <StrictMode>: its dev-only double effect/mount would start a second guest and burn the one-time QR.
createRoot(document.getElementById("root")!).render(<App />);
