import json

text = '{"name": "qantara", "items": [1, 2, {"ok": true}], "meta": {"b": 5, "a": 4}}'
data = json.loads(text)
print(data["name"], data["items"][0], data["items"][2]["ok"], data["meta"]["a"])
print(json.dumps({"b": 2, "a": 1}, sort_keys=True))
print(json.dumps(json.loads('{"z": [3, 1], "a": {"y": 2, "x": 1}}'), sort_keys=True))
obj = data["items"][2]
print(obj["ok"])
print(data["items"][1])
print(json.dumps(data, sort_keys=True))
