import math
import json
import re
import hashlib
import base64
import os
import sys

print(math.gcd(48, 18))
print(math.lcm(4, 6))
print(math.factorial(6))
print(math.isnan(0.0))
print(math.isnan(float("nan")))

print(hashlib.sha256("abc".encode()).hexdigest())
print(hashlib.md5("abc".encode()).hexdigest())
enc = base64.b64encode("hello".encode())
print(enc.decode())
print(base64.b64decode(enc).decode())

text = "a=1 b=22 c=333"
matches = re.finditer("([a-z]+)=([0-9]+)", text)
for m in matches:
    print(m.group(1), m.group(2))
print(re.sub("([0-9]+)", "<\\1>", "a1b22"))
print(re.split("[,;]", "a,b;c"))

data = {"name": "qantara", "role": "translator"}
with open("_qantara_v4.json", "w") as f:
    json.dump(data, f)
with open("_qantara_v4.json", "r") as g:
    loaded = json.load(g)
print(loaded["name"], loaded["role"])

print(os.environ.get("QANTARA_MISSING_ENV_KEY", "fallback"))
sys.stderr.write("this goes to stderr\n")
print("stderr via print", file=sys.stderr)
print("done")
