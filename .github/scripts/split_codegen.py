import re, os, sys

def scan_item_end(text, start):
    i = start
    n = len(text)
    depth = 0
    seen_brace = False
    while i < n:
        c = text[i]
        if c == '/' and i + 1 < n and text[i+1] == '/':
            j = text.find('\n', i)
            i = n if j == -1 else j + 1
            continue
        if c == '/' and i + 1 < n and text[i+1] == '*':
            j = text.find('*/', i + 2)
            i = n if j == -1 else j + 2
            continue
        if c == 'r' and i + 1 < n and text[i+1] in '#"':
            j = i + 1
            hashes = 0
            while j < n and text[j] == '#':
                hashes += 1
                j += 1
            if j < n and text[j] == '"':
                closer = '"' + '#' * hashes
                k = text.find(closer, j + 1)
                i = n if k == -1 else k + len(closer)
                continue
        if c == '"':
            j = i + 1
            while j < n:
                if text[j] == '\\':
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            i = j
            continue
        if c == "'":
            j = i + 1
            if j < n and text[j] == '\\':
                j += 2
                while j < n and text[j] != "'":
                    j += 1
                if j < n:
                    j += 1
            elif j + 1 < n and text[j+1] == "'":
                j += 2
            else:
                j = i + 1
            i = j
            continue
        if c == '{':
            depth += 1
            seen_brace = True
            i += 1
            continue
        if c == '}':
            depth -= 1
            i += 1
            if seen_brace and depth == 0:
                return i
            continue
        if c == ';' and not seen_brace and depth == 0:
            return i + 1
        i += 1
    return n

def extract_top_items(text):
    items = []
    n = len(text)
    pat = re.compile(r'^(pub(\([^)]*\))?\s+)?(fn|struct|enum|impl|const|static|type|mod)\b', re.M)
    pos = 0
    while pos < n:
        m = pat.search(text, pos)
        if not m:
            break
        start = m.start()
        if start != 0 and text[start-1] != '\n':
            pos = m.end()
            continue
        end = scan_item_end(text, start)
        items.append((start, end, text[start:end]))
        pos = end
    return items

def first_line(s):
    return s.splitlines()[0]

def split_codegen(text):
    items = extract_top_items(text)
    by_name = {}
    impl_gen = None
    first_start = items[0][0]
    header = text[:first_start]
    for start, end, body in items:
        head = first_line(body)
        if head.startswith('impl Gen'):
            impl_gen = body
            continue
        m = re.match(r'^(?:pub\s+)?(?:fn|struct|enum|const|static|type|mod)\s+(\w+)', head)
        name = m.group(1) if m else head
        by_name[name] = body

    lines = impl_gen.splitlines(keepends=True)
    assert lines[0].startswith('impl Gen')
    starts = [i for i, l in enumerate(lines) if l.startswith('    fn ')]
    end_idx = None
    for i in range(len(lines)-1, 0, -1):
        if lines[i].rstrip('\n') == '}':
            end_idx = i
            break
    assert end_idx is not None
    methods = {}
    for j, st in enumerate(starts):
        en = starts[j+1] if j+1 < len(starts) else end_idx
        block = ''.join(lines[st:en]).rstrip('\n') + '\n'
        assert block.rstrip().endswith('}'), block[:80]
        m = re.match(r'    fn (\w+)', lines[st])
        assert m, lines[st]
        name = m.group(1)
        block = '    pub(crate) fn ' + block[len('    fn '):]
        methods[name] = block

    assert 'HELPERS' in by_name
    helpers_text = by_name['HELPERS'].replace('const HELPERS:', 'pub(crate) const HELPERS:', 1)

    def pub_top(body, name):
        if name in ('generate',):
            return body
        if body.startswith('pub '):
            return body
        if body.startswith('pub(crate)'):
            return body
        if body.startswith('impl'):
            return body
        m = re.match(r'^(fn|struct|enum|const|static|type)\b', body)
        if m:
            return 'pub(crate) ' + body
        return body

    mod_names = ['builtins','expr','func','lib_std','runtime','stmt']
    header = header.rstrip()
    if header.endswith('#[derive(Clone)]'):
        header = header[:-len('#[derive(Clone)]')].rstrip()
    mod_rs = []
    mod_rs.append(header + '\n\n')
    for mn in mod_names:
        mod_rs.append(f'mod {mn};\n')
    mod_rs.append('\nuse runtime::HELPERS;\n\n')

    pd = '#[derive(Clone)]\n' + by_name['PartialDef'].replace('struct PartialDef', 'pub(crate) struct PartialDef', 1)
    pd = re.sub(r'^    (fname|bound|params):', r'    pub(crate) \1:', pd, flags=re.M)
    gen_struct = by_name['Gen'].replace('struct Gen', 'pub(crate) struct Gen', 1)
    gen_struct = re.sub(r'^    (\w+):', r'    pub(crate) \1:', gen_struct, flags=re.M)

    mod_rs.append(pd.rstrip('\n') + '\n\n')
    mod_rs.append(gen_struct.rstrip('\n') + '\n\n')

    mod_top = ['stmt_has_try','is_num_arith','as_f64_code','arith_kind_int','as_i64_code','bin_sym','has_yield','always_returns','generate','escape_str_lit','escape_fmt','pattern_captures']
    for nm in mod_top:
        if nm in by_name:
            body = by_name[nm]
            if nm != 'generate':
                body = pub_top(body, nm)
            mod_rs.append(body.rstrip('\n') + '\n\n')

    shared_methods = ['fresh','line','block','expr_ty','copy_val','gen_cond','bind_var_line','gen_pattern','gen_bound','gen_args_typed','to_vec_expr']
    mod_rs.append('impl Gen {\n')
    for nm in shared_methods:
        mod_rs.append(methods[nm].rstrip('\n') + '\n\n')
    mod_rs.append('}\n')
    mod_rs_text = ''.join(mod_rs)

    groups = {
        'runtime': [],
        'expr': ['class_str_expr','gen_expr_stmt','render_value','str_of_expr','gen_expr','gen_compare','gen_method_call','push_value_str','emit_format','emit_percent_format','gen_str_method','gen_list_method','gen_dict_method','gen_set_method','gen_deque_method'],
        'stmt': ['gen_stmt','check_try_body','gen_aug_assign','aug_combine'],
        'func': ['gen_class','gen_one_method','try_gen_partial'],
        'lib_std': ['module_attr_code','module_call_code'],
        'builtins': ['gen_call','key_expr_for','gen_minmax','gen_sorted','gen_map_filter'],
    }
    all_assigned = set(shared_methods)
    for g, ms in groups.items():
        for m in ms:
            assert m in methods, f'missing method {m}'
            all_assigned.add(m)
    unused = set(methods) - all_assigned
    assert not unused, f'unassigned methods: {unused}'

    files = {}
    files['mod.rs'] = mod_rs_text
    files['runtime.rs'] = helpers_text.rstrip('\n') + '\n'
    header_use = header + '\n\nuse super::*;\n\n'
    for g in ['expr','stmt','func','lib_std','builtins']:
        parts = [header_use, 'impl Gen {\n']
        for m in groups[g]:
            parts.append(methods[m].rstrip('\n') + '\n\n')
        parts[-1] = parts[-1].rstrip('\n') + '\n'
        parts.append('}\n')
        files[g + '.rs'] = ''.join(parts)
    return files

if __name__ == '__main__':
    path = 'src/codegen.rs'
    text = open(path).read()
    files = split_codegen(text)
    os.makedirs('src/codegen', exist_ok=True)
    for name, content in files.items():
        with open(os.path.join('src/codegen', name), 'w') as f:
            f.write(content)
        print(name, len(content), content.count('\n'))
    os.remove(path)
    for tmp in ['.github/scripts/split_codegen.py', '.github/workflows/refactor.yml']:
        if os.path.exists(tmp):
            os.remove(tmp)
    print('split done')
