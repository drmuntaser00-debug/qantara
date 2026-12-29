import json

report = {"name": "qantara", "status": "ok"}
with open("json_report_out.json", "w") as f:
    json.dump(report, f)
with open("json_report_out.json", "r") as g:
    loaded = json.load(g)
print("report:", loaded["name"], loaded["status"])
items = ["alpha", "beta"]
print("items:", len(items))
