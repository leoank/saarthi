#!/bin/sh
# EXP-20261225-8eskt4, run 1: the counts over the transcripts of the machine it runs on. No text, id or path is printed.
cd "$(dirname "$0")" && python3 shapes.py && python3 agents.py && python3 joins.py
