// Small programs put into a machine that works, beside Python: `curl`, for
// the few options a server is tried with, and `pip`, which fetches the real
// pip the first time it is asked. Each gives way to a real one once that is
// installed.

// The folder Python keeps a person's packages in is named by its version (scripts/instance-image.py).
const PYTHON = "python3.14";

const CURL = `#!/usr/bin/python3 -I
"""curl, as far as a server is tried with it: -s -S -i -I -v -L -f -k -o -X -d -H -A -b -u -m -w '%{http_code}'."""
import base64, getopt, os, sys, urllib.error, urllib.parse, urllib.request
for real in ("/usr/bin/curl", "/bin/curl"):
    try:
        with open(real, "rb") as file:
            if file.read(4) == b"\\x7fELF":
                os.execv(real, [real] + sys.argv[1:])
    except OSError:
        pass
def stop(words, code):
    if words and (not quiet or loud):
        print("curl: " + words, file=sys.stderr)
    sys.exit(code)
quiet = loud = False
LONG = ["silent", "show-error", "include", "head", "verbose", "location", "fail", "insecure", "output=", "request=", "data=", "data-raw=", "data-binary=", "data-urlencode=", "json=", "header=", "user-agent=", "cookie=", "user=", "max-time=", "connect-timeout=", "write-out=", "compressed", "get", "url=", "no-buffer", "noproxy="]
try:
    given, urls = getopt.gnu_getopt(sys.argv[1:], "sSiIvLfko:X:d:H:A:b:u:m:w:GN", LONG)
except getopt.GetoptError as problem:
    stop(f"{problem} (this is a small curl: python3 can do the rest)", 2)
names = [name for name, _ in given]
has = lambda *wanted: any(name in names for name in wanted)
last = lambda *wanted: next((value for name, value in reversed(given) if name in wanted), None)
quiet, loud = has("-s", "--silent"), has("-S", "--show-error")
urls += [value for name, value in given if name == "--url"]
if not urls:
    stop("no address given", 2)
headers, parts = {}, []
for name, value in given:
    if name in ("-H", "--header"):
        key, _, rest = value.partition(":")
        headers[key.strip()] = rest.strip()
    elif name in ("-A", "--user-agent"):
        headers["User-Agent"] = value
    elif name in ("-b", "--cookie"):
        headers["Cookie"] = value
    elif name in ("-u", "--user"):
        headers["Authorization"] = "Basic " + base64.b64encode(value.encode()).decode()
    elif name in ("-d", "--data", "--data-binary", "--json") and value.startswith("@"):
        with (sys.stdin.buffer if value == "@-" else open(value[1:], "rb")) as file:
            parts.append(file.read())
    elif name == "--data-urlencode":
        key, eq, rest = value.partition("=")
        parts.append((key + eq + urllib.parse.quote(rest) if eq else urllib.parse.quote(value)).encode())
    elif name in ("-d", "--data", "--data-raw", "--data-binary", "--json"):
        parts.append(value.encode())
body = b"&".join(parts) if parts else None
if has("--json"):
    headers.setdefault("Content-Type", "application/json")
    headers.setdefault("Accept", "application/json")
headers.setdefault("User-Agent", "curl/8")
headers.setdefault("Accept", "*/*")
class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None
opener = urllib.request.build_opener(*([] if has("-L", "--location") else [Stay]))
code = 0
for url in urls:
    url = url if "://" in url else "http://" + url
    data = body
    if has("-G", "--get") and body:
        url, data = url + ("&" if "?" in url else "?") + body.decode(), None
    method = last("-X", "--request") or ("HEAD" if has("-I", "--head") else "POST" if data is not None else "GET")
    try:
        answer = opener.open(urllib.request.Request(url, data, headers, method=method), timeout=float(last("-m", "--max-time") or 120))
    except urllib.error.HTTPError as problem:
        answer = problem
    except (OSError, ValueError) as problem:
        why = getattr(problem, "reason", problem)
        if last("-w", "--write-out"):
            print(last("-w", "--write-out").replace("%{http_code}", "000").replace("\\\\n", "\\n"), end="")
        stop(f"({28 if isinstance(why, TimeoutError) else 7}) {url}: {why}", 28 if isinstance(why, TimeoutError) else 7)
    text = answer.read()
    head = f"HTTP/1.1 {answer.status} {answer.reason}\\r\\n" + "".join(f"{key}: {value}\\r\\n" for key, value in answer.headers.items()) + "\\r\\n"
    if has("-v", "--verbose"):
        print("".join("< " + line + "\\n" for line in head.split("\\r\\n")[:-1]), end="", file=sys.stderr)
    if has("-f", "--fail") and answer.status >= 400:
        code, text, head = 22, b"", ""
        if not quiet or loud:
            print(f"curl: (22) the server answered {answer.status}", file=sys.stderr)
    where = last("-o", "--output")
    with (open(where, "wb") if where else os.fdopen(os.dup(1), "wb")) as out:
        if has("-i", "--include", "-I", "--head"):
            out.write(head.encode())
        out.write(text)
    said = last("-w", "--write-out")
    if said:
        for name, value in (("http_code", answer.status), ("response_code", answer.status), ("size_download", len(text)), ("content_type", answer.headers.get("Content-Type", "")), ("url_effective", answer.url)):
            said = said.replace("%{" + name + "}", str(value))
        print(said.replace("\\\\n", "\\n").replace("\\\\t", "\\t"), end="", flush=True)
sys.exit(code)
`;

// pip itself is not in the image: this file stands where it will be, in the
// person's own packages, and the first time it is asked it fetches the real
// one there. (Python then finds the folder `pip` before this `pip.py`.)
const PIP = `"""pip: the real one is fetched from PyPI the first time."""
import hashlib, io, json, os, sys, urllib.request, zipfile
SCHEME = "@SCHEME@"
here = os.path.dirname(os.path.abspath(__file__))
if not os.path.isdir(os.path.join(here, "pip")):
    try:
        about = json.load(urllib.request.urlopen(SCHEME + "://pypi.org/pypi/pip/json", timeout=60))
        wheel = next(one for one in about["urls"] if one["filename"].endswith("none-any.whl"))
        address = SCHEME + "://" + wheel["url"].split("://", 1)[1]
        held = urllib.request.urlopen(address, timeout=120).read()
    except Exception as problem:
        sys.exit(f"pip: it could not be fetched from PyPI: {problem}")
    if hashlib.sha256(held).hexdigest() != wheel["digests"]["sha256"]:
        sys.exit("pip: what was fetched is not the file PyPI names: nothing was installed")
    zipfile.ZipFile(io.BytesIO(held)).extractall(here)
os.execv(sys.executable, [sys.executable, "-m", "pip"] + sys.argv[1:])
`;

const PIP_COMMAND = `#!/bin/sh
exec python3 -m pip "$@"
`;

// How pip is told to work here. Only packages in pure Python or built for
// this machine: nothing here compiles one. In a page the index is asked
// over plain http, since it is the page that asks PyPI, over https
// (web.mjs); what comes is checked against the index's SHA-256, as always.
const pipConf = (scheme) => `[global]
index-url = ${scheme}://pypi.org/simple
${scheme === "http" ? "trusted-host = pypi.org\n  files.pythonhosted.org\n" : ""}only-binary = :all:
break-system-packages = true
disable-pip-version-check = true
progress-bar = off
no-compile = true
[install]
user = true
`;

// What `pip install` puts beside its packages (flask, gunicorn) is found by name.
const PROFILE = 'export PATH="$HOME/.local/bin:$PATH"\n';

// The files, for a machine whose network is a page's own (`isPage`) or a
// real one: each with the user that writes it, and its mode.
export function programs(isPage) {
  const scheme = isPage ? "http" : "https";
  return [
    { path: "/usr/local/bin/curl", mode: "755", user: "root", text: CURL },
    { path: "/usr/local/bin/pip", mode: "755", user: "root", text: PIP_COMMAND },
    { path: "/usr/local/bin/pip3", mode: "755", user: "root", text: PIP_COMMAND },
    { path: "/etc/pip.conf", mode: "644", user: "root", text: pipConf(scheme) },
    { path: "/etc/profile.d/local-bin.sh", mode: "644", user: "root", text: PROFILE },
    { path: `/home/user/.local/lib/${PYTHON}/site-packages/pip.py`, mode: "644", user: "user", text: PIP.replace("@SCHEME@", scheme) },
  ];
}
