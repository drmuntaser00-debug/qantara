import pathlib

p = pathlib.Path('fixtures/74_json2.py')
s = p.read_text(encoding='utf-8')
old = 'print(json.dumps({"z": [3, 1], "a": {"y": 2, "x": 1}}, sort_keys=True))'
new = 'print(json.dumps(json.loads(\'{"z": [3, 1], "a": {"y": 2, "x": 1}}\'), sort_keys=True))'
if s.count(old) != 1:
    raise SystemExit('fix2 anchor count %d' % s.count(old))
p.write_text(s.replace(old, new, 1), encoding='utf-8')
