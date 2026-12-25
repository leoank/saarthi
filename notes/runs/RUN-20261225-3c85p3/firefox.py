"""Prints a file with Firefox, without a window, over geckodriver: firefox.py <html> <pdf> <backgrounds: 0|1>."""

import base64
import json
import subprocess
import sys
import time
import urllib.request

page, pdf, backgrounds = sys.argv[1:4]
port = 4517


def call(path, **body):
    r = urllib.request.Request(f"http://127.0.0.1:{port}{path}", json.dumps(body).encode(), {"content-type": "application/json"})
    return json.load(urllib.request.urlopen(r))["value"]


driver = subprocess.Popen(["geckodriver", "--port", str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    time.sleep(1)
    options = {"args": ["-headless"], "binary": sys.argv[4]}
    s = call("/session", capabilities={"alwaysMatch": {"moz:firefoxOptions": options}})["sessionId"]
    call(f"/session/{s}/url", url=f"file://{page}")
    time.sleep(1)
    margin = dict(top=0, bottom=0, left=0, right=0)
    data = call(f"/session/{s}/print", background=backgrounds == "1", shrinkToFit=False, page=dict(width=21.0, height=29.7), margin=margin)
    open(pdf, "wb").write(base64.b64decode(data))
    urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/session/{s}", method="DELETE"))
finally:
    driver.terminate()
    driver.wait()
