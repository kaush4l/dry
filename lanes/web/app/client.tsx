"use client";
// The page is all browser work (events stream, unkernel), so it is one client component.
import { App } from "@dry/ui";

const lanes = [
  { name: "java", base: "/lane/java" },
  { name: "python", base: "/lane/python" },
  { name: "bun", base: "/lane/bun" },
];

export function Client() {
  return <App lanes={lanes} />;
}
