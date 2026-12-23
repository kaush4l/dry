// The page's own names in a script of the app's.
//
// `location` belongs to the preview's frame and cannot be replaced, so where
// a script names it, it is given another name for a stand-in that knows the
// app's own address (preview.mjs):
//
//   location.href = "/a"                     ──►  dryLocation.href = "/a"
//   window.location.reload()                 ──►  dryLocation.reload()
//   (location) => location.pathname          ──►  as it was: there it is a name of the script's own
//
// Only where it is used as the page's: a property of that name of something
// else, or a name the script itself gave (a parameter, a `const`, an import)
// is left. (In a text it is renamed too: `onclick="location.href = …"` in
// one is code by and by.) No whole reader of JavaScript: it knows
// brackets, texts and comments, and from them where such a name holds.

// The names the page can be meant by, then `location`, then a use of it.
const LOCATION = /(?<![\w$.\-'"`])(?:(window|document|self|globalThis)\s*\.\s*)?location(?=\s*(?:\.\s*(?:href|pathname|search|hash|host|hostname|origin|port|protocol|assign|replace|reload|toString)\b|=(?![=>])))/g;
// (And patterns, `/["{]/`, which stand where a value may begin.)
const COMMENTS_AND_TEXTS = /\/\*[\s\S]*?\*\/|(?<![:\\])\/\/[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|(?<=[(,=:[!&|?{};]\s*)\/(?![*/])(?:[^\\/\n[]|\\.|\[(?:[^\]\\\n]|\\.)*\])+\/[a-z]*/g;
// How far back what a name is part of is looked for, in letters.
const NEAR = 5000;
const CLOSES = { "(": ")", "[": "]", "{": "}" };

export function script(code) {
  if (!code.includes("location")) return code;
  let places; // read once, when a bare `location` is there
  const isOwn = (at) => (places ??= ownPlaces(code, "location")).some(([from, to]) => at >= from && at < to);
  // (`var self = this`: an object of the script's. `window` and `document` given as parameters are
  // the page's own all the same, in the way libraries wrap themselves.)
  const isSelfOwn = /\bself\s*=\s*this\b/.test(code);
  return code.replace(LOCATION, (all, page, at) => ((page ? page === "self" && isSelfOwn : isOwn(at)) ? all : "dryLocation"));
}

// Where in `code` the name is one the script gave: [from, to] of each scope.
function ownPlaces(code, name) {
  // (Of the same length, so a place in it is the same place in the code.)
  const bare = code.replace(COMMENTS_AND_TEXTS, (all) => " ".repeat(all.length));
  const { around, ends } = brackets(bare);
  const places = [];
  for (const { index: at } of bare.matchAll(new RegExp(`(?<![\\w$])${name}(?![\\w$])`, "g"))) {
    const place = scopeOf(bare, at, at + name.length, around, ends);
    if (place) places.push(place);
  }
  return places;
}

// For each place in it, the bracket it is in (-1: none); for each opening one, where it closes.
function brackets(bare) {
  const [around, ends, open] = [new Int32Array(bare.length), new Map(), []];
  for (let at = 0; at < bare.length; at++) {
    const letter = bare[at];
    if (")]}".includes(letter) && open.length) {
      const last = open.findLastIndex((from) => CLOSES[bare[from]] === letter);
      if (last >= 0) ends.set(open.splice(last)[0], at);
    }
    around[at] = open.at(-1) ?? -1;
    if (letter in CLOSES) open.push(at);
  }
  return { around, ends };
}

// The scope of the name that stands from `at` to `end`, when it is given there; else null.
function scopeOf(bare, at, end, around, ends) {
  const before = (to) => bare.slice(Math.max(0, to - 200), to).trimEnd();
  const after = (from) => bare.slice(from, from + 200).trimStart();
  const holds = (bracket) => (bracket < 0 ? [0, bare.length] : [bracket, ends.get(bracket) ?? bare.length]);
  // What follows a list of parameters, or a `for (…)`, belongs to it.
  const body = (from, to) => {
    let next = to;
    while (/\s/.test(bare[next])) next++;
    if (bare.startsWith("=>", next)) next += 2;
    while (/\s/.test(bare[next])) next++;
    if (bare[next] === "{") return [from, ends.get(next) ?? bare.length];
    const inside = around[next] ?? -1;
    while (next < bare.length && !(around[next] === inside && /[,;)\]}]/.test(bare[next])) && ends.get(inside) !== next) next++;
    return [from, next];
  };

  const [left, right] = [before(at), after(end)];
  if (right.startsWith("=>")) return body(at, end); // location => …
  if (/(?<![\w$.])(?:function\s*\*?|class)$/.test(left)) return holds(around[at]);
  if (/(?:\bas|\bimport|[{,])$/.test(left)) {
    const isImport = /(?<![\w$.])import\b[^;=()]*$/.test(bare.slice(Math.max(0, at - NEAR), at));
    if (isImport && !/^as\b/.test(right)) return holds(-1);
  }
  // Else it stands alone in a list or a pattern, or right after `const`.
  if (!/(?:[({[,:]|\.\.\.|(?<![\w$.])(?:let|const|var))$/.test(left) || !/^(?:[,)}\]]|=(?!=)|of\b|in\b|;|$)/.test(right)) {
    // (`let location` with no `;` after it.)
    return /(?<![\w$.])(?:let|const|var)$/.test(left) ? holds(around[at]) : null;
  }
  // Out of the patterns it is in: { a: [location] }.
  let [from, bracket] = [at, around[at]];
  while (bracket >= 0 && bare[bracket] !== "(" && isPattern(bare, bracket, ends)) [from, bracket] = [bracket, around[bracket]];
  if (isDeclared(bare, from, bracket, around)) {
    const isFor = bare[bracket] === "(" && /(?<![\w$.])for(?:\s+await)?$/.test(before(bracket));
    return isFor ? body(bracket, (ends.get(bracket) ?? bare.length) + 1) : holds(bracket);
  }
  if (bare[bracket] !== "(") return null;
  const close = ends.get(bracket) ?? bare.length;
  const next = after(close + 1);
  const isAsked = /(?<![\w$.])(?:if|while|for|switch|with)$/.test(before(bracket));
  return next.startsWith("=>") || (next.startsWith("{") && !isAsked) ? body(bracket, close + 1) : null;
}

// Whether the `{` or `[` starts a pattern (`const { a } =`, `({ a }) =>`), not a block or a value.
function isPattern(bare, bracket, ends) {
  const left = bare.slice(Math.max(0, bracket - 200), bracket).trimEnd();
  const right = bare.slice((ends.get(bracket) ?? bare.length) + 1).slice(0, 200).trimStart();
  return /(?:[({[,:]|\.\.\.|(?<![\w$.])(?:let|const|var))$/.test(left) && /^(?:[,)}\]]|=(?![=>])|of\b|in\b)/.test(right);
}

// Whether what stands at `from`, in `bracket`, is one of the names of a `let a = 1, b`.
function isDeclared(bare, from, bracket, around) {
  let start = from - 1;
  while (start > bracket && from - start < NEAR && !(around[start] === bracket && bare[start] === ";")) start--;
  let said = "";
  for (let at = start + 1; at < from; at++) said += around[at] === bracket ? bare[at] : " ";
  return /(?<![\w$.])(?:let|const|var)\s+(?:[^;]*,\s*)?$/.test(said.replace(/^[({[]/, ""));
}
