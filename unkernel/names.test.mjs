// Which `location` of a script is the page's. By hand: node --test unkernel/names.test.mjs
import assert from "node:assert";
import { test } from "node:test";
import { script } from "./names.mjs";


const same = (code) => assert.equal(script(code), code);
const to = (code, wanted) => assert.equal(script(code), wanted);
test("a name of the script's own is left", () => {
  same('function show(location){return location.pathname}');
  same('history.listen(({location}) => render(location.pathname))');
  same('history.listen(({ action, location }) => { render(location.pathname) })');
  same('let location; location = ctx');
  same('let location\nlocation = ctx');
  same('const location = useLocation();\nconst from = location.search;');
  same('let a = f(1, 2), location = b; location.hash');
  same('const { a: { b, location }, c } = x; location.href');
  same('const { place: location } = x; location.href');
  same('import { location } from "./x.js"; location.href');
  same('import {\n a,\n b as location\n} from "./x.js"; location.href');
  same('import location from "./x.js"; location.href');
  same('import * as location from "./x.js"; location.href');
  same('for (const location of all) { print(location.href) }');
  same('try {} catch (location) { location.href }');
  same('class R { go(to, location = {}) { return location.pathname } }');
  same('rows.map(location => location.hash)');
  same('rows.map(async (n, [location]) => location.hash)');
  same('function location() {} location.href = 1');
  same('const s = "let location"; /* (location) => { */ f("a location b")');
  same('var self = this; self.location = 3');
  same('a.location = 1; x = { location: 2 }; a?.location.href');
});
test("the page's is given its stand-in", () => {
  to('location.href = "/x"', 'dryLocation.href = "/x"');
  to('location = "/x"', 'dryLocation = "/x"');
  to('if (a) window.location.reload()', 'if (a) dryLocation.reload()');
  to('(function (window, document) { window.location.href; document . location = 1 })(window, document)', '(function (window, document) { dryLocation.href; dryLocation = 1 })(window, document)');
  to('function show(location){return location.pathname}\nlocation.href = show(window.location)', 'function show(location){return location.pathname}\ndryLocation.href = show(window.location)');
  to('rows.map(location => location.hash); location.hash', 'rows.map(location => location.hash); dryLocation.hash');
  to('rows.map((location) => location.hash, location.hash)', 'rows.map((location) => location.hash, dryLocation.hash)');
  to('for (const location of all) { location.href } location.href', 'for (const location of all) { location.href } dryLocation.href');
  to('function f() { const location = 1; location.href } location.href', 'function f() { const location = 1; location.href } dryLocation.href');
  to('if (go(location)) { location.href = "/" }', 'if (go(location)) { dryLocation.href = "/" }');
  to('const x = { location }; location.href', 'const x = { location }; dryLocation.href');
  to('f({ location: location }); g([location], 1); location.href', 'f({ location: location }); g([location], 1); dryLocation.href');
  to('export { a as location }; location.href', 'export { a as location }; dryLocation.href');
  to('const q = /["({]/.test(a), b = location.href', 'const q = /["({]/.test(a), b = dryLocation.href');
  to('let a = 1\nlocation = "/y"', 'let a = 1\ndryLocation = "/y"');
  to('const here = `${location.href}`', 'const here = `${dryLocation.href}`');
});
test("a large script is soon read", () => {
  // (A megabyte, as a library in one file may be.)
  const one = 'function f(a){var b=[a,{location}],c="location";return g(location,a.location.href)};'; const code = one.repeat(12000);
  const from = Date.now(); script(code + "location.href"); assert.ok(Date.now() - from < 1500, `${Date.now() - from} ms for ${code.length} letters`);
});
