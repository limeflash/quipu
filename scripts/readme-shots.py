#!/usr/bin/env python3
"""Screenshots of the Quipu page for the README, made from invented data.

    python scripts/readme-shots.py [--build] [--out DIR] [--only NAME[,NAME]] [--keep]

Nothing here comes from a real memory. The script
  1. builds two demo homes, .quipu-demo (this PC, space `demo`) and
     .quipu-demo-mac (a second machine), fills each with half of the invented
     week of scripts/demo-space.py, pairs them through a folder store
     (.quipu-demo-store) and syncs, so the space is written on two machines;
  2. starts `quipu ui` on the first home, drives headless Microsoft Edge over the
     DevTools protocol at 1440x900, device scale 2, and saves a PNG per screen;
  3. converts each to WebP at 1440 px wide (the 2x capture, scaled down: crisp text)
     into docs/screenshots/, and stops everything it started.

Needs: Python 3 (standard library only), Microsoft Edge (or Chrome/Chromium; set
QUIPU_SHOT_BROWSER to its path), ffmpeg with libwebp on PATH (the converter), the
built `target/release/quipu[.exe]` and `ui/dist` (--build runs `cargo build --release`
and `trunk build --release` first; they are built anyway if missing).

Everything lives in a throwaway profile, <temp>/quipu-readme-profile, which the processes are told
is their home: the real ~/.quipu, the agents' settings and the accounts of the person running this
are never read or written, and none of their paths or names can reach a picture.
"""

import argparse
import base64
import importlib.util
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
from datetime import datetime, timedelta, timezone

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = ".exe" if os.name == "nt" else ""
QUIPU = os.path.join(ROOT, "target", "release", "quipu" + EXE)
ASSETS = os.path.join(ROOT, "ui", "dist")
WIDTH, HEIGHT, SCALE = 1440, 900, 2

# Everything the demo touches lives in one throwaway profile that the processes are told is their
# home (USERPROFILE and HOME), so the page's Settings screen finds no agents, accounts or paths of
# the real person, and the header reads "~/.quipu-demo". The real ~/.quipu is never touched.
PROFILE = os.path.join(tempfile.gettempdir(), "quipu-readme-profile")
THIS = os.path.join(PROFILE, ".quipu-demo")  # the machine the page runs on
OTHER = os.path.join(PROFILE, ".quipu-demo-mac")  # a second machine of the same space
STORE = os.path.join(PROFILE, ".quipu-demo-store")  # the folder they sync through

# The chain of models the demo space is set up with. No key is written anywhere:
# the models answer "ready" because nothing has failed, not because anything was tried.
BACKENDS = ["ollama deepseek-v4.1-flash", "codex gpt-6.1-terra low hourly=20 daily=100"]


def load_demo_space():
    spec = importlib.util.spec_from_file_location("demo_space", os.path.join(ROOT, "scripts", "demo-space.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def env_for(home):
    return dict(os.environ, QUIPU_HOME=home, USERPROFILE=PROFILE, HOME=PROFILE)


def run(cmd, home=None, **kw):
    return subprocess.run(cmd, env=env_for(home) if home else None, check=True, **kw)


def quipu(home, *args, **kw):
    return run([QUIPU, *args, "--space", "demo"], home=home, **kw)


# ---------------------------------------------------------------- the demo homes


def make_homes():
    demo = load_demo_space()
    assert os.path.basename(PROFILE) == "quipu-readme-profile"  # only our own folder is ever removed
    shutil.rmtree(PROFILE, ignore_errors=True)
    os.makedirs(STORE)
    demo.build(THIS, QUIPU, 0, env_for(THIS))
    demo.build(OTHER, QUIPU, 1, env_for(OTHER))
    for home in (THIS, OTHER):
        with open(os.path.join(home, "demo", "config"), "a", encoding="utf-8") as f:
            f.writelines(f"backend = {b}\n" for b in BACKENDS)
            f.write(f"sync = folder {STORE}\n")
    # Pair: the string goes from one process to the other through a pipe, never to a screen.
    shown = subprocess.run([QUIPU, "pair", "show", "--space", "demo"], env=env_for(THIS),
                           check=True, capture_output=True, text=True)
    run([QUIPU, "pair", "join", "--space", "demo"], home=OTHER, input=shown.stdout, text=True, capture_output=True)
    quipu(OTHER, "sync", "--quiet")
    quipu(THIS, "sync", "--quiet")
    # A machine announces the system it really runs on, and this PC is Windows. The second machine
    # of the demo is a Mac in the story, so its announcement is renamed in the folder store.
    renamed = 0
    for dirpath, _, files in os.walk(STORE):
        if "about-windows" in files and os.path.basename(dirpath) != machine_id(THIS):
            os.replace(os.path.join(dirpath, "about-windows"), os.path.join(dirpath, "about-macos"))
            renamed += 1
    assert renamed == 1, renamed
    quipu(THIS, "sync", "--quiet")
    quipu(OTHER, "sync", "--quiet")
    write_calls(THIS)
    write_calls(OTHER)
    write_searches(THIS)
    write_permissions(THIS)
    for home in (THIS, OTHER):
        quipu(home, "reindex")


def machine_id(home):
    with open(os.path.join(home, "demo", "config"), encoding="utf-8") as f:
        for line in f:
            if line.startswith("machine_id"):
                return line.split("=")[1].strip()


def write_calls(home):
    """The log of the model calls that wrote the records, so the page shows a memory that is
    being compressed. Invented numbers, like everything else here."""
    demo = load_demo_space()
    now = datetime.now(timezone.utc)
    mine = {s["id"] for s in demo_sessions(home)}
    path = os.path.join(home, "demo", "state", "calls.jsonl")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        for n, (project, goal, hours_ago, _) in enumerate(demo.SESSIONS):
            if f"demo-{n:02d}" not in mine:
                continue
            for k in range(2):
                f.write(json.dumps({
                    "at": (now - timedelta(hours=hours_ago, minutes=k * 12)).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "session": f"demo-{n:02d}", "project": project,
                    "backend": "ollama:deepseek-v4.1-flash", "in": 5200 + 310 * n + 90 * k, "cached": 0,
                    "out": 640 + 40 * n, "records": 2 + k, "dropped": 0, "attempts": 1,
                    "ms": 8200 + 350 * n, "dry_run": False}) + "\n")


# Searches of the week that found something, and how many led to opening a record: oldest day first.
SEARCHES = [(4, 1), (6, 3), (9, 5), (8, 3), (3, 2), (5, 3), (7, 4)]


def write_searches(home):
    """The log of the agents' searches (time, process, what, the ids found or opened)."""
    now = int(time.time())
    path = os.path.join(home, "demo", "state", "recall")
    with open(path, "w", encoding="utf-8") as f:
        for day, (found, opened) in enumerate(SEARCHES):
            for n in range(found):
                at = now - (len(SEARCHES) - 1 - day) * 86400 - 600 * (n + 1)
                f.write(f"{at}\t{day}{n}\tsearch\t{'%032x' % (day * 100 + n + 1)}\n")
                if n < opened:
                    f.write(f"{at + 5}\t{day}{n}\tget\t{'%032x' % (day * 100 + n + 1)}\n")


# What a person said that sounds like a lasting permission: (title, their words, project).
PERMISSIONS = [
    ("Push small documentation fixes straight to main", "Typos and broken links do not need a branch, just push them.", "@user"),
    ("Deploy to staging whenever the tests pass", "Said while the pipeline was being set up.", "github.com/acme/storefront"),
]


def write_permissions(home):
    folder = os.path.join(home, "demo", "state", "permissions")
    os.makedirs(folder, exist_ok=True)
    now = int(time.time())
    for n, (title, what, project) in enumerate(PERMISSIONS):
        record = {"id": "%032x" % (0xA1 + n), "hlc": now * 1000, "machine": "%016x" % 1,
                  "kind": "preference" if project == "@user" else "decision", "origin": "captured",
                  "project": project, "session": "demo-00", "title": title, "what": what}
        with open(os.path.join(folder, "%032x.json" % (0xB1 + n)), "w", encoding="utf-8") as f:
            json.dump({"refused": False, "at": now - 3600 * (n + 1), "record": record}, f)


def demo_sessions(home):
    """Which of the invented sessions this home holds: even ones on this PC, odd ones on the other."""
    part = 0 if home == THIS else 1
    demo = load_demo_space()
    return [{"id": f"demo-{n:02d}"} for n in range(len(demo.SESSIONS)) if n % 2 == part]


# -------------------------------------------------------------------- processes


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def start_page(port):
    proc = subprocess.Popen([QUIPU, "ui", "--space", "demo", "--no-open", "--port", str(port), "--assets", ASSETS],
                            env=env_for(THIS), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    line = proc.stdout.readline().strip()  # the URL, with the key: used, never printed
    if not line.startswith("http://127.0.0.1:"):
        raise SystemExit("quipu ui did not start")
    return proc, line


def find_browser():
    for p in (os.environ.get("QUIPU_SHOT_BROWSER"),
              r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
              r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
              r"C:\Program Files\Google\Chrome\Application\chrome.exe",
              "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
              "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
              shutil.which("chromium"), shutil.which("google-chrome")):
        if p and os.path.exists(p):
            return p
    raise SystemExit("no Edge or Chrome found; set QUIPU_SHOT_BROWSER")


def start_browser(port, profile):
    return subprocess.Popen([find_browser(), "--headless=new", f"--remote-debugging-port={port}", "--remote-allow-origins=*",
                             f"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check", "--hide-scrollbars",
                             "--disable-gpu", "--force-color-profile=srgb", f"--window-size={WIDTH},{HEIGHT}", "about:blank"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


# ------------------------------------------------------- a tiny websocket + DevTools


class Socket:
    """Just enough of RFC 6455 for the DevTools protocol: text frames, masked going out."""

    def __init__(self, url):
        host, rest = url[len("ws://"):].split("/", 1)
        h, p = host.split(":")
        self.s = socket.create_connection((h, int(p)), timeout=60)
        key = base64.b64encode(os.urandom(16)).decode()
        self.s.sendall((f"GET /{rest} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                        f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        head = b""
        while b"\r\n\r\n" not in head:
            head += self.s.recv(1)
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise SystemExit("the browser refused the websocket")
        self.buf = b""

    def _read(self, n):
        while len(self.buf) < n:
            chunk = self.s.recv(1 << 20)
            if not chunk:
                raise SystemExit("the browser closed the connection")
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def send(self, text):
        data = text.encode()
        n = len(data)
        head = b"\x81" + (bytes([0x80 | n]) if n < 126 else b"\xfe" + struct.pack(">H", n) if n < 65536 else b"\xff" + struct.pack(">Q", n))
        mask = os.urandom(4)
        self.s.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def recv(self):
        message = b""
        while True:
            b0, b1 = self._read(2)
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack(">H", self._read(2))[0]
            elif n == 127:
                n = struct.unpack(">Q", self._read(8))[0]
            data = self._read(n)  # the server never masks
            op = b0 & 0x0F
            if op == 9:  # ping: not expected from Chrome, answered anyway
                continue
            if op == 8:
                raise SystemExit("the browser closed the page")
            message += data
            if b0 & 0x80:
                return message.decode()


class Page:
    def __init__(self, port):
        deadline = time.time() + 30
        while True:
            try:
                targets = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=2))
                page = next(t for t in targets if t["type"] == "page")
                break
            except Exception:
                if time.time() > deadline:
                    raise SystemExit("the browser did not come up")
                time.sleep(0.3)
        self.ws = Socket(page["webSocketDebuggerUrl"])
        self.n = 0

    def call(self, method, **params):
        self.n += 1
        self.ws.send(json.dumps({"id": self.n, "method": method, "params": params}))
        while True:
            m = json.loads(self.ws.recv())
            if m.get("id") == self.n:
                if "error" in m:
                    raise SystemExit(f"{method}: {m['error']}")
                return m["result"]

    def js(self, expr):
        r = self.call("Runtime.evaluate", expression=expr, returnByValue=True, awaitPromise=True)
        if "exceptionDetails" in r:
            raise SystemExit(f"js failed: {expr[:80]}: {r['exceptionDetails'].get('text')}")
        return r["result"].get("value")

    def wait(self, expr, what, seconds=20):
        deadline = time.time() + seconds
        while time.time() < deadline:
            if self.js(expr):
                return
            time.sleep(0.2)
        raise SystemExit(f"timed out waiting for {what}")

    def shot(self, path):
        data = self.call("Page.captureScreenshot", format="png", captureBeyondViewport=False)["data"]
        with open(path, "wb") as f:
            f.write(base64.b64decode(data))


# ---------------------------------------------------------------------- the screens

# Finds a clickable element by its visible text and clicks it.
CLICK = """(label => {
  const els = [...document.querySelectorAll('button, a, [role=button], [role=tab]')];
  const el = els.find(e => e.textContent.trim().replace(/\\s+/g, ' ').startsWith(label));
  if (!el) return false; el.click(); return true; })(%s)"""


def click(page, label):
    page.wait(CLICK.replace("el.click()", "true") % json.dumps(label), f"the button {label!r}")
    page.js(CLICK % json.dumps(label))
    time.sleep(0.8)


def settle(page, seconds=1.5):
    time.sleep(seconds)


def search(page, query):
    """Types into the search field the way a person does, so the page's own handlers run."""
    click(page, "Records")
    page.js("document.querySelector('input[type=search], input[placeholder*=Search]').focus()")
    page.call("Input.insertText", text=query)
    page.wait("document.body.innerText.includes('found by') || document.querySelectorAll('.row').length > 0", "search results")
    time.sleep(1.5)


def section(page, name, text):
    """A section of the page, with the card that says `text` at the top of the picture."""
    click(page, name)
    page.wait(f"document.querySelector('main').innerText.toLowerCase().includes({json.dumps(text.lower())})", text)
    page.js("""(text => { const all = [...document.querySelectorAll('main .card, main section')];
      const card = all.filter(e => e.innerText.toLowerCase().includes(text)).pop();
      window.scrollTo(0, card.getBoundingClientRect().top + scrollY - 90); })(%s)""" % json.dumps(text.lower()))


SCREENS = [
    # name, what to do before the picture
    ("overview", lambda p: click(p, "Overview")),
    ("records", lambda p: click(p, "Records")),
    ("sessions", lambda p: click(p, "Sessions")),
    ("machines", lambda p: click(p, "Machines")),
    ("settings", lambda p: click(p, "Settings")),
    ("writing", lambda p: section(p, "Settings", "Who writes the records")),
    ("permissions", lambda p: section(p, "About you", "Permissions")),
    ("models", lambda p: click(p, "Models & cost")),
    ("search", lambda p: search(p, "cache")),
]


def check_clean(page, name):
    """A picture with the person's own name, home path or a failure on it is not written."""
    import getpass
    # Only the text that is inside the picture: below the fold of Settings the page states the data folder.
    text = page.js("""(() => { const out = [], w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n; (n = w.nextNode());) { const r = document.createRange(); r.selectNodeContents(n);
        const b = r.getBoundingClientRect(); if (b.width && b.top < innerHeight && b.bottom > 0) out.push(n.textContent); }
      return out.join(' | '); })()""").lower()
    for bad in (getpass.getuser(), os.path.expanduser("~"), "users\\", "imported", "key="):
        if bad and bad.lower() in text:
            at = text.index(bad.lower())
            raise SystemExit(f"{name}: the page shows {bad!r} ({text[max(0, at - 40):at + 40]!r}); not written")


def convert(png, webp):
    run(["ffmpeg", "-y", "-loglevel", "error", "-i", png, "-vf", f"scale={WIDTH}:{HEIGHT}:flags=lanczos",
         "-c:v", "libwebp", "-quality", "88", "-compression_level", "6", webp])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--build", action="store_true", help="build the binary and the page first")
    ap.add_argument("--out", default=os.path.join(ROOT, "docs", "screenshots"))
    ap.add_argument("--only", help="comma-separated screen names")
    ap.add_argument("--keep", action="store_true", help="keep the PNGs (in <out>/png)")
    args = ap.parse_args()
    if not shutil.which("ffmpeg"):
        raise SystemExit("ffmpeg (with libwebp) is needed to write WebP")
    if args.build or not os.path.exists(QUIPU):
        run(["cargo", "build", "--release"], cwd=ROOT)
    if args.build or not os.path.exists(os.path.join(ASSETS, "index.html")):
        run(["trunk", "build", "--release"], cwd=os.path.join(ROOT, "ui"))
    os.makedirs(args.out, exist_ok=True)
    wanted = set(args.only.split(",")) if args.only else None

    make_homes()
    profile = tempfile.mkdtemp(prefix="quipu-shots-")
    procs = []
    try:
        page_proc, url = start_page(free_port())
        procs.append(page_proc)
        cdp_port = free_port()
        procs.append(start_browser(cdp_port, profile))
        page = Page(cdp_port)
        page.call("Emulation.setDeviceMetricsOverride", width=WIDTH, height=HEIGHT, deviceScaleFactor=SCALE, mobile=False)
        page.call("Page.enable")
        page.call("Page.navigate", url=url)
        page.wait("document.body && document.body.innerText.includes('Overview')", "the page")
        time.sleep(2)
        pngs = os.path.join(args.out, "png")
        os.makedirs(pngs, exist_ok=True)
        for name, act in SCREENS:
            if wanted and name not in wanted:
                continue
            act(page)
            settle(page)
            check_clean(page, name)
            png = os.path.join(pngs, name + ".png")
            page.shot(png)
            convert(png, os.path.join(args.out, name + ".webp"))
            print("wrote", name + ".webp")
        if not args.keep:
            shutil.rmtree(pngs, ignore_errors=True)
    finally:
        for p in reversed(procs):
            if os.name == "nt":  # the browser has children of its own
                subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True)
            else:
                p.terminate()
        for p in procs:
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
        shutil.rmtree(profile, ignore_errors=True)
        if not args.keep:
            shutil.rmtree(PROFILE, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
