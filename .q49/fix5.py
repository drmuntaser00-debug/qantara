import pathlib
p = pathlib.Path('tests/v049.rs')
s = p.read_text(encoding='utf-8')
key = '&proj.join("b_ok.py")'
i = s.find(key)
if i < 0:
    raise SystemExit('not found')
j = s.find(');', i) + 2
bs = chr(92)
q = chr(34)
block = key + ',\n        ' + q + 'if __name__ == ' + bs + q + '__main__' + bs + q + ':' + bs + 'n    print(' + bs + q + 'second module still runs' + bs + q + ')' + bs + 'n' + q + ',\n    );'
s = s[:i] + block + s[j:]
p.write_text(s, encoding='utf-8')
print('ok')
