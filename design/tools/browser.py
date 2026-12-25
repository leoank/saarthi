"""A headless Chrome that opens a page where it lies, on a disk or a server, as somebody who looks at it would.

It is steered over a pipe with Chrome's own protocol, so it needs nothing beside the browser."""

import base64
import json
import os
import subprocess
import tempfile


class Browser:
    def __init__(self, bars=False):
        """`bars` leaves the scrollbars, which take their width from the page as they do for somebody with a mouse."""
        self.home = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        out, self.write = os.pipe()
        self.read, into = os.pipe()

        def fds():  # Chrome reads from 3 and writes to 4
            a, b = os.dup(out), os.dup(into)
            os.dup2(a, 3)
            os.dup2(b, 4)

        self.chrome = subprocess.Popen(
            [os.environ["DESIGN_CHROME"], "--headless", "--remote-debugging-pipe", *([] if bars else ["--hide-scrollbars"]), f"--user-data-dir={self.home.name}"],
            preexec_fn=fds,
            close_fds=False,
            stderr=subprocess.DEVNULL,
        )
        os.close(out)
        os.close(into)
        self.rest, self.n, self.session, self.seen = b"", 0, None, []
        target = self.call("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.call("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
        self.call("Page.enable")
        self.call("Runtime.enable")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.chrome.terminate()
        self.chrome.wait()
        self.home.cleanup()

    def next(self):
        while b"\0" not in self.rest:
            more = os.read(self.read, 1 << 20)
            if not more:
                raise RuntimeError("Chrome has gone")
            self.rest += more
        one, self.rest = self.rest.split(b"\0", 1)
        return json.loads(one)

    def call(self, method, **params):
        self.n += 1
        said = {"id": self.n, "method": method, "params": params} | ({"sessionId": self.session} if self.session else {})
        os.write(self.write, json.dumps(said).encode() + b"\0")
        while True:
            got = self.next()
            if got.get("id") == self.n:
                if "error" in got:
                    raise RuntimeError(f"{method}: {got['error']['message']}")
                return got["result"]
            self.seen.append(got)

    def wait(self, method):
        while not any(e.get("method") == method for e in self.seen):
            self.seen.append(self.next())

    def view(self, width, height, scale=2, light=False, print_=False):
        self.call("Emulation.setDeviceMetricsOverride", width=width, height=height, deviceScaleFactor=scale, mobile=width < 600)
        scheme = {"name": "prefers-color-scheme", "value": "light" if light else "dark"}
        self.call("Emulation.setEmulatedMedia", media="print" if print_ else "screen", features=[scheme])

    def open(self, url):
        for to in ("about:blank", url):  # from a page to a `#` of its own nothing is loaded
            self.seen = []
            self.call("Page.navigate", url=to)
            self.wait("Page.loadEventFired")
        self.ask("await document.fonts.ready")

    def ask(self, script):
        """What `script`, the body of an async function, returns in the page."""
        got = self.call("Runtime.evaluate", expression=f"(async () => {{{script}}})()", awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in got:
            raise RuntimeError(got["exceptionDetails"]["exception"].get("description"))
        return got["result"].get("value")

    def shot(self, path):
        path.write_bytes(base64.b64decode(self.call("Page.captureScreenshot", format="png")["data"]))
        return path
