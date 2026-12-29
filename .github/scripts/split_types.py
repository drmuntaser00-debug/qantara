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

def make_pub_crate(body):
    lines = body.splitlines(True)
    for i, l in enumerate(lines):
        if l.startswith('#[') or l.startswith('//') or not l.strip():
            continue
        if l.startswith('impl'):
            return body
        if l.startswith('pub '):
            return body
        if l.startswith('pub(crate)'):
            return body
        m = re.match(r'^(fn|struct|enum|const|static|type)\b', l)
        if m:
            lines[i] = 'pub(crate) ' + l
            return ''.join(lines)
        return body
    return body

def split_types_files(text):
    items = extract_top_items(text)
    header = text[:items[0][0]].rstrip()
    first_attr = ''
    if header.endswith('#[derive(Debug, Clone, PartialEq)]'):
        first_attr = '#[derive(Debug, Clone, PartialEq)]\n'
        header = header[:-len('#[derive(Debug, Clone, PartialEq)]')].rstrip()
    entries = []
    prev = items[0][0]
    for (a, b, body) in items:
        gap = text[prev:a]
        pre = []
        glines = gap.splitlines()
        j = len(glines) - 1
        while j >= 0 and not glines[j].strip():
            j -= 1
        while j >= 0 and (glines[j].startswith('#[') or glines[j].startswith('//')):
            pre.insert(0, glines[j] + '\n')
            j -= 1
        full = ''.join(pre) + body
        head = None
        for l in full.splitlines():
            if l.startswith('#[') or l.startswith('//') or not l.strip():
                continue
            head = l
            break
        assert head is not None
        if head.startswith('impl'):
            m = re.match(r'^impl(?:<[^>]*>)?\s+([\w]+)', head)
            entries.append(('impl', m.group(1), full))
        else:
            m = re.match(r'^(?:pub(?:\([^)]*\))?\s+)?(fn|struct|enum|const|static|type)\s+(\w+)', head)
            assert m, head
            entries.append((m.group(1), m.group(2), full))
        prev = b

    mod_names = ['ArgDefault','ArgSpec','ArgInfo','Ty','impl_Ty','DefVal','FuncSig','ModuleEnv',
                 'MethodDef','MethodInfo','ClassInfo','ProgramInfo','elem_type_of_iter',
                 'need_args','no_kwargs','def_val_of','def_val_ty','def_val_to_expr',
                 'BoundArg','BoundCall','bind_call']
    assign = {}
    for kind, name, full in entries:
        key = name if kind != 'impl' else 'impl_' + name
        assign.setdefault(key, []).append(full)

    def take(key):
        assert key in assign, f'missing {key}'
        return assign[key]

    groups = {
        'expr': ['path_name','key_fn_ty','infer_lambda_body','arith_kind','infer_ty','method_call_ty','call_ty'],
        'stdlib': ['SUPPORTED_MODULES','SUPPORTED_MODULES_TEXT','impl_ModuleEnv','is_builtin_exception','module_attr_ty','module_call_ty'],
        'classes': ['find_super_method','method_mutates','substitute_expr','method_param_spec'],
        'collect': ['RawClass','collect_pattern_captures','Scan','impl_Scan','stmts_have_yield','stmts_have_return',
                    'first_yield_ty','infer_return','scan_return_stmts','collect_program',
                    'annotation_ty','parse_arg_spec'],
    }
    files = {}
    for g in ['expr','stdlib','classes','collect']:
        parts = [header + '\n\nuse super::*;\n\n']
        for key in groups[g]:
            for body in take(key):
                b = body.rstrip('\n') + '\n'
                if g in ('expr','classes','collect') or key in ('is_builtin_exception','module_attr_ty','module_call_ty'):
                    if not b.lstrip().startswith('pub'):
                        b = make_pub_crate(b)
                parts.append(b + '\n')
        files[g + '.rs'] = ''.join(parts)

    mod_rs = [header + '\n\n']
    mod_rs.append('mod classes;\nmod collect;\nmod expr;\nmod stdlib;\n\n')
    mod_rs.append('pub(crate) use classes::find_super_method;\n')
    mod_rs.append('pub use collect::{annotation_ty, collect_program, parse_arg_spec, stmts_have_return, stmts_have_yield};\n')
    mod_rs.append('pub use expr::{infer_ty, path_name};\n')
    mod_rs.append('pub use stdlib::{is_builtin_exception, module_attr_ty, module_call_ty, SUPPORTED_MODULES, SUPPORTED_MODULES_TEXT};\n')
    mod_rs.append('pub(crate) use classes::{method_mutates, method_param_spec, substitute_expr};\n')
    mod_rs.append('pub(crate) use collect::{collect_pattern_captures, first_yield_ty, infer_return, scan_return_stmts, RawClass, Scan};\n')
    mod_rs.append('pub(crate) use expr::{arith_kind, call_ty, infer_lambda_body, key_fn_ty, method_call_ty};\n\n')
    for key in mod_names:
        if key.startswith('impl_'):
            for body in take(key):
                mod_rs.append(body.rstrip('\n') + '\n\n')
        else:
            for body in take(key):
                b = body
                if key == 'ArgDefault' and first_attr:
                    b = first_attr + b
                if key in ('need_args','no_kwargs'):
                    b = make_pub_crate(body)
                mod_rs.append(b.rstrip('\n') + '\n\n')
    files['mod.rs'] = ''.join(mod_rs)

    assigned = set(mod_names)
    for g, keys in groups.items():
        assigned.update(keys)
    leftover = set(assign.keys()) - assigned
    assert not leftover, f'leftover: {leftover}'
    return files

if __name__ == '__main__':
    path = 'src/types.rs'
    text = open(path).read()
    files = split_types_files(text)
    os.makedirs('src/types', exist_ok=True)
    for name, content in files.items():
        with open(os.path.join('src/types', name), 'w') as f:
            f.write(content)
        print(name, len(content), content.count('\n'))
    os.remove(path)
    for tmp in ['.github/scripts/split_types.py', '.github/workflows/refactor-types.yml']:
        if os.path.exists(tmp):
            os.remove(tmp)
    print('types split done')
