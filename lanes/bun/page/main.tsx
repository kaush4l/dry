// The chat page of this lane: the shared React components, talking to this same server.
import { App } from "@dry/ui";
import "@dry/ui/app.css";
import { createRoot } from "react-dom/client";

createRoot(document.getElementById("root")!).render(<App lanes={[{ name: "bun", base: "" }]} />);
