"""Prints a file with Chrome: chrome.py <html> <pdf> <backgrounds: 0|1>."""

import base64
import sys
from pathlib import Path

from browser import Browser

page, pdf, backgrounds = sys.argv[1:4]
with Browser() as b:
    b.view(1200, 900)
    b.open(f"file://{page}")
    b.call("Emulation.setEmulatedMedia", media="")
    b.call("Emulation.clearDeviceMetricsOverride")
    data = b.call("Page.printToPDF", printBackground=backgrounds == "1", preferCSSPageSize=True)["data"]
    Path(pdf).write_bytes(base64.b64decode(data))
