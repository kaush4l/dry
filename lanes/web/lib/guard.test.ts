import { expect, test } from "bun:test";
import { hostAllowed, originAllowed, portOfHost } from "./guard";

test("host: localhost and 127.0.0.1 with any port", () => {
  for (const h of ["localhost", "localhost:3000", "127.0.0.1", "127.0.0.1:8081", "LOCALHOST:3000"]) {
    expect(hostAllowed(h)).toBe(true);
  }
});

test("host: everything else is refused", () => {
  const bad = [
    null,
    "",
    "evil.com",
    "localhost.evil.com",
    "localhost.evil.com:3000",
    "evil.com:3000",
    "localhost:3000@evil.com",
    "localhost@evil.com",
    "evil.com/localhost",
    "127.0.0.1.evil.com",
    "127.0.0.10",
    "[::1]:3000",
    "localhost:",
    "localhost:abc",
    " localhost",
    "localhost:3000 ",
  ];
  for (const h of bad) expect(hostAllowed(h)).toBe(false);
});

test("origin: missing is allowed", () => {
  expect(originAllowed(null, 3000)).toBe(true);
});

test("origin: own port and 3000", () => {
  expect(originAllowed("http://localhost:4000", 4000)).toBe(true);
  expect(originAllowed("http://127.0.0.1:4000", 4000)).toBe(true);
  expect(originAllowed("http://localhost:3000", 4000)).toBe(true);
  expect(originAllowed("http://127.0.0.1:3000", 4000)).toBe(true);
});

test("origin: everything else is refused", () => {
  const bad = [
    "",
    "null",
    "http://evil.com",
    "http://localhost.evil.com:3000",
    "http://localhost:3000@evil.com",
    "http://localhost:4001",
    "https://localhost:3000",
    "http://localhost",
    "http://localhost:3000/",
    "http://[::1]:3000",
  ];
  for (const o of bad) expect(originAllowed(o, 4000)).toBe(false);
});

test("portOfHost", () => {
  expect(portOfHost("localhost:3000")).toBe(3000);
  expect(portOfHost("127.0.0.1")).toBe(80);
  expect(portOfHost(null)).toBe(80);
});
