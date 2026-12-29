#!/bin/sh
set -e
base64 -d patch/apply.py.gz.b64 | gunzip > /tmp/qantara_apply.py
python3 /tmp/qantara_apply.py
