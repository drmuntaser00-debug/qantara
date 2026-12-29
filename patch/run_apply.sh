#!/bin/sh
set -e
base64 -d patch/apply.py.gz.b64 | gunzip > patch/_apply.py
python3 patch/_apply.py
rm -f patch/_apply.py
python3 patch/fixup.py
