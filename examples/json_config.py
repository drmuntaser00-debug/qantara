import json

config_text = '{"service": "qantara", "port": 8080, "debug": false, "modules": ["math", "json", "re"]}'
config = json.loads(config_text)
print("service:", config["service"])
print("port:", int(config["port"]))
print("debug:", config["debug"])
mods = config["modules"]
print("modules:", len(mods))
for i in range(len(mods)):
    print("-", mods[i])

out = {"mode": "offline", "service": "qantara"}
path = "qantara_config_out.json"
with open(path, "w") as f:
    f.write(json.dumps(out))
with open(path, "r") as f:
    raw = f.read()
loaded = json.loads(raw)
print(loaded["mode"], loaded["service"])
print(json.dumps(out))
