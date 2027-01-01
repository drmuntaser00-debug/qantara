import json
import os
import subprocess
import sys

ROOT = os.getcwd()
Q = os.path.join(ROOT, 'target', 'release', 'qantara')


def run(cmd, cwd=None, timeout=600, capture=True):
    return subprocess.run(cmd, cwd=cwd, timeout=timeout, capture_output=capture, text=True)


print('cloning TheAlgorithms/Python')
r = run(['git', 'clone', '--depth', '1', 'https://github.com/TheAlgorithms/Python', '/tmp/algo'], timeout=300)
print('clone rc', r.returncode)

os.makedirs('/tmp/algout', exist_ok=True)
r = run([Q, 'build', '/tmp/algo', '-o', '/tmp/algout', '--lenient', '--quiet'], timeout=900)
print('convert rc', r.returncode)
print((r.stdout or '')[-400:])
print((r.stderr or '')[-400:])
report = json.load(open('/tmp/algout/report.json'))
print('summary', json.dumps(report['summary']))

bad = set(e['path'] for e in report['third_party'])
files = sorted(
    f['path'] for f in report['files']
    if f['lang'] == 'py' and f['status'] == 'converted' and f['path'] not in bad
)
print('clean converted files:', len(files))
sample = files[:150]

os.makedirs('/tmp/one', exist_ok=True)
ok = 0
timeout_n = 0
convert_fail = 0
build_fail = 0
crashes = []
for i, rel in enumerate(sample):
    py = os.path.join('/tmp/algo', rel)
    d = '/tmp/one/%d' % i
    os.makedirs(d, exist_ok=True)
    rs = os.path.join(d, 'main.rs')
    binp = os.path.join(d, 'prog')
    r = run([Q, py, '-o', rs, '--lenient'], timeout=60)
    if r.returncode != 0 or not os.path.exists(rs):
        convert_fail += 1
        crashes.append((rel, 'convert_fail', (r.stderr or '')[-160:]))
        continue
    r = run(['rustc', '--edition=2021', rs, '-o', binp], timeout=300)
    if r.returncode != 0:
        build_fail += 1
        crashes.append((rel, 'build_fail', (r.stderr or '')[-160:]))
        continue
    try:
        r = run([binp], cwd=d, timeout=5)
        if r.returncode == 0:
            ok += 1
        else:
            msg = (r.stderr or '').strip().splitlines()
            first = next((l for l in msg if 'panicked' in l or 'NotImplemented' in l or 'Error' in l), msg[0] if msg else 'rc=%d' % r.returncode)
            crashes.append((rel, 'panic' if 'panicked' in (r.stderr or '') else 'exit_%d' % r.returncode, first[:200]))
    except subprocess.TimeoutExpired:
        timeout_n += 1
        crashes.append((rel, 'timeout', ''))

print('sample:', len(sample), 'ok:', ok, 'timeout:', timeout_n, 'convert_fail:', convert_fail, 'build_fail:', build_fail, 'crashes:', len(crashes))
from collections import Counter
causes = Counter()
for rel, kind, msg in crashes:
    key = kind
    m = msg.split('could not translate function')[1][:80] if 'could not translate function' in msg else msg
    causes[key] += 1
print('by kind:', causes.most_common())
for rel, kind, msg in crashes[:60]:
    print('CRASH', rel, '|', kind, '|', msg.replace('\n', ' ')[:180])
with open('/tmp/scan_result.txt', 'w') as f:
    f.write('sample %d ok %d timeout %d convert_fail %d build_fail %d\n' % (len(sample), ok, timeout_n, convert_fail, build_fail))
    for rel, kind, msg in crashes:
        f.write('%s | %s | %s\n' % (rel, kind, msg.replace('\n', ' ')[:180]))
