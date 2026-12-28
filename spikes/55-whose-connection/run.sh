#!/bin/sh
# EXP-20261228-r1475x: what macOS says of a local connection, at a terminal and as a job of launchd. On macOS 27 it says another thing
# from inside this script than when `python3 -I probe.py` is typed: run both.
exec /usr/bin/python3 -I "$(dirname "$0")/probe.py"
