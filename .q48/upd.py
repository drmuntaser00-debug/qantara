def rd(p):
    return open(p, encoding='utf-8').read()

def wr(p, s):
    open(p, 'w', encoding='utf-8').write(s)

cl = rd('CHANGELOG.md')
new = rd('.q48/changelog.md')
if 'v0.48.0' not in cl:
    i = cl.find('\n## ')
    cl = cl[:i + 1] + new + cl[i + 1:] if i != -1 else cl + '\n' + new
    wr('CHANGELOG.md', cl)

rm = rd('README.md')
rn = rd('.q48/readme.md')
if 'v0.48.0' not in rm:
    a = rm.find('## ما الجديد في v0.47.0')
    rm = rm[:a] + rn + rm[a:] if a != -1 else rm + '\n' + rn
    wr('README.md', rm)

for p in ('Cargo.toml', 'Cargo.lock'):
    s = rd(p)
    if '0.47.0' in s:
        wr(p, s.replace('version = "0.47.0"', 'version = "0.48.0"'))

print('docs updated')
