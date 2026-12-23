import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown } from "./markdown";
const html = (t: string) => renderToStaticMarkup(<Markdown text={t} />);
test("raw html is shown as text", () => {
  expect(html("<script>alert(1)</script>")).not.toContain("<script>");
});
test("only http links", () => {
  expect(html("[x](javascript:alert(1))")).not.toContain("href");
  expect(html("[x](https://a.b)")).toContain('href="https://a.b"');
});
test("lists, code and bold", () => {
  expect(html("- a\n- b")).toContain("<ul><li>a</li><li>b</li></ul>");
  expect(html("```\nx<y\n```")).toContain("x&lt;y");
  expect(html("**hi**")).toContain("<strong>hi</strong>");
});
