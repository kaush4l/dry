import type { Metadata, Viewport } from "next";
import "@dry/ui/app.css";

export const metadata: Metadata = { title: "dry", description: "Chat with an engine and watch what happens inside." };
export const viewport: Viewport = { width: "device-width", initialScale: 1, colorScheme: "dark", themeColor: "#0b0f14" };

export default function Layout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body style={{ margin: 0, background: "#0b0f14" }}>{children}</body>
    </html>
  );
}
