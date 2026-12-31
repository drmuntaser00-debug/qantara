//! Python-subset runtime compiled into every emitted module (raw-int mode).
//! Intrinsics named `wasm_*` are emitted inline as wasm instructions.

pub const RUNTIME_SRC: &str = r###"
def __q_alloc(size):
    p = (wasm_load32(16) + 7) & -8
    e = p + size
    ms = wasm_memsize() * 65536
    if e > ms:
        need = (e - ms + 65535) // 65536
        if wasm_memgrow(need) < 0:
            wasm_trap()
    wasm_store32(16, e)
    return p

def __q_str_copy(src, ln):
    p = __q_alloc(ln + 4)
    wasm_store32(p, ln)
    i = 0
    while i < ln:
        wasm_store8(p + 4 + i, wasm_load8(src + i))
        i += 1
    return p | 4

def __q_out_flush():
    ln = wasm_load32(20)
    if ln > 0:
        wasm_fd_write(64, ln)
        wasm_store32(20, 0)

def __q_out_byte(c):
    ln = wasm_load32(20)
    if ln >= 65472:
        __q_out_flush()
        ln = 0
    wasm_store8(64 + ln, c)
    wasm_store32(20, ln + 1)

def __q_out_append_str(v):
    p = v & -8
    ln = wasm_load32(p)
    i = 0
    while i < ln:
        __q_out_byte(wasm_load8(p + 4 + i))
        i += 1

def __q_print_val(v):
    __q_out_append_str(__q_value_to_str(v))

def __q_print_space():
    __q_out_byte(32)

def __q_print_nl():
    __q_out_byte(10)
    __q_out_flush()

def __q_str_eq(a, b):
    pa = a & -8
    pb = b & -8
    la = wasm_load32(pa)
    lb = wasm_load32(pb)
    if la != lb:
        return 1
    i = 0
    while i < la:
        if wasm_load8(pa + 4 + i) != wasm_load8(pb + 4 + i):
            return 1
        i += 1
    return 9

def __q_str_cmp(a, b):
    pa = a & -8
    pb = b & -8
    la = wasm_load32(pa)
    lb = wasm_load32(pb)
    n = la
    if lb < n:
        n = lb
    i = 0
    while i < n:
        ca = wasm_load8(pa + 4 + i)
        cb = wasm_load8(pb + 4 + i)
        if ca != cb:
            if ca < cb:
                return -1
            return 1
        i += 1
    if la < lb:
        return -1
    if la > lb:
        return 1
    return 0

def __q_str_concat(a, b):
    pa = a & -8
    pb = b & -8
    la = wasm_load32(pa)
    lb = wasm_load32(pb)
    p = __q_alloc(la + lb + 4)
    wasm_store32(p, la + lb)
    i = 0
    while i < la:
        wasm_store8(p + 4 + i, wasm_load8(pa + 4 + i))
        i += 1
    i = 0
    while i < lb:
        wasm_store8(p + 4 + la + i, wasm_load8(pb + 4 + i))
        i += 1
    return p | 4

def __q_int_to_str(n):
    if n == 0:
        return "0"
    neg = 0
    if n < 0:
        neg = 1
        n = 0 - n
    pos = 64
    while n > 0:
        d = n % 10
        pos -= 1
        wasm_store8(pos, d + 48)
        n = n // 10
    if neg == 1:
        pos -= 1
        wasm_store8(pos, 45)
    return __q_str_copy(pos, 64 - pos)

def __q_kind(v):
    t = v & 7
    if t <= 1:
        return 0
    if t == 3:
        return 1
    if t == 4:
        return 2
    if t == 5:
        return 3
    return 4

def __q_val_int(v):
    if (v & 7) == 1:
        return (v >> 3) & 1
    return v >> 3

def __q_truthy(v):
    t = v & 7
    if t == 0:
        if (v >> 3) != 0:
            return 1
        return 0
    if t == 1:
        return (v >> 3) & 1
    if t == 2:
        return 0
    if t == 3:
        if wasm_f_is_zero(v) == 1:
            return 0
        return 1
    if wasm_load32(v & -8) != 0:
        return 1
    return 0

def __q_value_to_str(v):
    t = v & 7
    if t == 4:
        return v
    if t == 0:
        return __q_int_to_str(v >> 3)
    if t == 1:
        if ((v >> 3) & 1) == 1:
            return "True"
        return "False"
    if t == 2:
        return "None"
    if t == 3:
        return __q_float_to_str(v)
    return __q_list_to_str(v)

def __q_to_f(v):
    if __q_kind(v) == 1:
        return v
    return wasm_f_from_int(v)

def __q_add(a, b):
    ka = __q_kind(a)
    kb = __q_kind(b)
    if ka == 2 and kb == 2:
        return __q_str_concat(a, b)
    if ka == 1 or kb == 1:
        return wasm_f_add(__q_to_f(a), __q_to_f(b))
    if ka == 0 and kb == 0:
        return (__q_val_int(a) + __q_val_int(b)) << 3
    wasm_trap()

def __q_sub(a, b):
    if __q_kind(a) == 1 or __q_kind(b) == 1:
        return wasm_f_sub(__q_to_f(a), __q_to_f(b))
    return (__q_val_int(a) - __q_val_int(b)) << 3

def __q_mul(a, b):
    if __q_kind(a) == 1 or __q_kind(b) == 1:
        return wasm_f_mul(__q_to_f(a), __q_to_f(b))
    return (__q_val_int(a) * __q_val_int(b)) << 3

def __q_div(a, b):
    fa = __q_to_f(a)
    fb = __q_to_f(b)
    if wasm_f_is_zero(fb) == 1:
        wasm_trap()
    return wasm_f_div(fa, fb)

def __q_floordiv(a, b):
    if __q_kind(a) == 0 and __q_kind(b) == 0:
        x = __q_val_int(a)
        y = __q_val_int(b)
        if y == 0:
            wasm_trap()
        q = x // y
        r = x % y
        if r != 0:
            if (r < 0) != (y < 0):
                q -= 1
        return q << 3
    fb = __q_to_f(b)
    if wasm_f_is_zero(fb) == 1:
        wasm_trap()
    return wasm_f_floor(wasm_f_div(__q_to_f(a), fb))

def __q_mod(a, b):
    if __q_kind(a) == 0 and __q_kind(b) == 0:
        x = __q_val_int(a)
        y = __q_val_int(b)
        if y == 0:
            wasm_trap()
        r = x % y
        if r != 0:
            if (r < 0) != (y < 0):
                r += y
        return r << 3
    fb = __q_to_f(b)
    if wasm_f_is_zero(fb) == 1:
        wasm_trap()
    fa = __q_to_f(a)
    q = wasm_f_floor(wasm_f_div(fa, fb))
    return wasm_f_sub(fa, wasm_f_mul(q, fb))

def __q_pow(a, b):
    if __q_kind(a) == 0 and __q_kind(b) == 0:
        e = __q_val_int(b)
        if e < 0:
            wasm_trap()
        base = __q_val_int(a)
        acc = 1
        while e > 0:
            if (e & 1) == 1:
                acc = acc * base
            base = base * base
            e = e >> 1
        return acc << 3
    wasm_trap()

def __q_neg(v):
    if __q_kind(v) == 1:
        return wasm_f_neg(v)
    return (0 - __q_val_int(v)) << 3

def __q_abs(v):
    if __q_kind(v) == 1:
        return wasm_f_abs(v)
    n = __q_val_int(v)
    if n < 0:
        n = 0 - n
    return n << 3

def __q_cmp(a, b):
    ka = __q_kind(a)
    kb = __q_kind(b)
    if (ka == 0 or ka == 1) and (kb == 0 or kb == 1):
        if ka == 0 and kb == 0:
            x = __q_val_int(a)
            y = __q_val_int(b)
            if x < y:
                return -1
            if x > y:
                return 1
            return 0
        fa = __q_to_f(a)
        fb = __q_to_f(b)
        if wasm_f_lt(fa, fb) == 1:
            return -1
        if wasm_f_gt(fa, fb) == 1:
            return 1
        return 0
    if ka == 2 and kb == 2:
        return __q_str_cmp(a, b)
    if ka == 4 and kb == 4:
        return 0
    if ka == 3 and kb == 3 and a == b:
        return 0
    return 2

def __q_eq(a, b):
    if __q_cmp(a, b) == 0:
        return 9
    return 1

def __q_ne(a, b):
    if __q_cmp(a, b) == 0:
        return 1
    return 9

def __q_lt(a, b):
    c = __q_cmp(a, b)
    if c == 2:
        wasm_trap()
    if c == -1:
        return 9
    return 1

def __q_le(a, b):
    c = __q_cmp(a, b)
    if c == 2:
        wasm_trap()
    if c == -1 or c == 0:
        return 9
    return 1

def __q_gt(a, b):
    c = __q_cmp(a, b)
    if c == 2:
        wasm_trap()
    if c == 1:
        return 9
    return 1

def __q_ge(a, b):
    c = __q_cmp(a, b)
    if c == 2:
        wasm_trap()
    if c == 1 or c == 0:
        return 9
    return 1

def __q_int_conv(v):
    t = v & 7
    if t == 0 or t == 1:
        return __q_val_int(v) << 3
    if t == 3:
        return wasm_f_to_int(v)
    if t == 4:
        p = v & -8
        ln = wasm_load32(p)
        i = 0
        neg = 0
        if ln > 0:
            if wasm_load8(p + 4) == 45:
                neg = 1
                i = 1
        if i >= ln:
            wasm_trap()
        acc = 0
        while i < ln:
            c = wasm_load8(p + 4 + i)
            if c < 48 or c > 57:
                wasm_trap()
            acc = acc * 10 + (c - 48)
            i += 1
        if neg == 1:
            acc = 0 - acc
        return acc << 3
    wasm_trap()

def __q_float_conv(v):
    t = v & 7
    if t == 3:
        return v
    if t == 0 or t == 1:
        return wasm_f_from_int(v)
    if t == 4:
        p = v & -8
        ln = wasm_load32(p)
        i = 0
        neg = 0
        if ln > 0:
            if wasm_load8(p + 4) == 45:
                neg = 1
                i = 1
        acc = wasm_f_from_raw_int(0)
        frac = 0
        scale = wasm_f_from_raw_int(1)
        while i < ln:
            c = wasm_load8(p + 4 + i)
            if c == 46:
                if frac == 1:
                    wasm_trap()
                frac = 1
            else:
                if c < 48 or c > 57:
                    wasm_trap()
                d = c - 48
                if frac == 0:
                    acc = wasm_f_add(wasm_f_mul(acc, wasm_f_from_raw_int(10)), wasm_f_from_raw_int(d))
                else:
                    scale = wasm_f_mul(scale, wasm_f_from_raw_int(10))
                    acc = wasm_f_add(acc, wasm_f_div(wasm_f_from_raw_int(d), scale))
            i += 1
        if neg == 1:
            acc = wasm_f_neg(acc)
        return acc
    wasm_trap()

def __q_len(v):
    t = v & 7
    if t == 4 or t == 5:
        return wasm_load32(v & -8) << 3
    wasm_trap()

def __q_list_new(cap):
    h = __q_alloc(16)
    if cap < 0:
        wasm_trap()
    d = __q_alloc(8)
    if cap > 0:
        d = __q_alloc(cap * 8)
    wasm_store32(h, 0)
    wasm_store32(h + 4, cap)
    wasm_store32(h + 8, d)
    return h | 5

def __q_list_push(lst, v):
    h = lst & -8
    ln = wasm_load32(h)
    cap = wasm_load32(h + 4)
    if ln >= cap:
        nc = cap * 2
        if nc < 4:
            nc = 4
        nd = __q_alloc(nc * 8)
        od = wasm_load32(h + 8)
        i = 0
        while i < ln:
            wasm_store64(nd + i * 8, wasm_load64(od + i * 8))
            i += 1
        wasm_store32(h + 8, nd)
        wasm_store32(h + 4, nc)
    d = wasm_load32(h + 8)
    wasm_store64(d + ln * 8, v)
    wasm_store32(h, ln + 1)

def __q_list_index(lst, idxv):
    h = lst & -8
    ln = wasm_load32(h)
    i = __q_val_int(idxv)
    if i < 0:
        i = i + ln
    if i < 0 or i >= ln:
        wasm_trap()
    return i

def __q_list_get(lst, idxv):
    i = __q_list_index(lst, idxv)
    h = lst & -8
    d = wasm_load32(h + 8)
    return wasm_load64(d + i * 8)

def __q_list_set(lst, idxv, v):
    i = __q_list_index(lst, idxv)
    h = lst & -8
    d = wasm_load32(h + 8)
    wasm_store64(d + i * 8, v)

def __q_list_to_str(lst):
    h = lst & -8
    ln = wasm_load32(h)
    d = wasm_load32(h + 8)
    s = "["
    i = 0
    while i < ln:
        if i > 0:
            s = __q_str_concat(s, ", ")
        v = wasm_load64(d + i * 8)
        if (v & 7) == 4:
            s = __q_str_concat(s, "'")
            s = __q_str_concat(s, v)
            s = __q_str_concat(s, "'")
        else:
            s = __q_str_concat(s, __q_value_to_str(v))
        i += 1
    return __q_str_concat(s, "]")

def __q_dec_from_mant(m, k, digs, meta):
    i = 0
    while i < 100:
        wasm_store32(8192 + i * 4, 0)
        i += 1
    mm = m
    nl = 0
    while mm > 0:
        wasm_store32(8192 + nl * 4, mm % 1000000000)
        mm = mm // 1000000000
        nl += 1
    if nl == 0:
        wasm_store32(8192, 0)
        nl = 1
    c = 2
    cnt = k
    if k < 0:
        c = 5
        cnt = 0 - k
    i = 0
    while i < cnt:
        carry = 0
        j = 0
        while j < nl:
            t = wasm_load32(8192 + j * 4) * c + carry
            wasm_store32(8192 + j * 4, t % 1000000000)
            carry = t // 1000000000
            j += 1
        while carry > 0:
            wasm_store32(8192 + nl * 4, carry % 1000000000)
            carry = carry // 1000000000
            nl += 1
        i += 1
    top = nl - 1
    tv = wasm_load32(8192 + top * 4)
    dtop = 1
    while tv >= 10:
        tv = tv // 10
        dtop += 1
    L = top * 9 + dtop
    e = L - 1
    if k < 0:
        e = e + k
    full = 0
    j = top
    while j >= 0:
        width = 9
        if j == top:
            width = dtop
        vv = wasm_load32(8192 + j * 4)
        divisor = 1
        t = 1
        while t < width:
            divisor = divisor * 10
            t += 1
        t = 0
        while t < width:
            digit = vv // divisor
            wasm_store8(16384 + full, digit + 48)
            full += 1
            vv = vv % divisor
            divisor = divisor // 10
            t += 1
        j -= 1
    wasm_store32(meta, e)
    sticky = 0
    i = 20
    while i < L:
        if wasm_load8(16384 + i) != 48:
            sticky = 1
            break
        i += 1
    wasm_store32(meta + 4, sticky)
    i = 0
    while i < 20:
        if i < L:
            wasm_store8(digs + i, wasm_load8(16384 + i) - 48)
        else:
            wasm_store8(digs + i, 0)
        i += 1

def __q_cmp_dec(cdigs, clen, ce, bdigs, be, bsticky):
    if ce < be:
        return -1
    if ce > be:
        return 1
    i = 0
    while i < 20:
        cd = 0
        if i < clen:
            cd = wasm_load8(cdigs + i)
        bd = wasm_load8(bdigs + i)
        if cd < bd:
            return -1
        if cd > bd:
            return 1
        i += 1
    if bsticky != 0:
        return -1
    return 0

def __q_float_to_str(v):
    hi = wasm_f_bits_hi(v)
    lo = wasm_f_bits_lo(v)
    neg = 0
    if (hi >> 31) != 0:
        neg = 1
        hi = hi - 2147483648
    expb = (hi >> 20) & 2047
    frac = (hi & 1048575) * 4294967296 + lo
    if expb == 2047:
        if frac != 0:
            return "nan"
        if neg == 1:
            return "-inf"
        return "inf"
    if expb == 0 and frac == 0:
        if neg == 1:
            return "-0.0"
        return "0.0"
    m = frac
    k = -1074
    if expb != 0:
        m = frac + 4503599627370496
        k = expb - 1075
    lo_m = m * 2 - 1
    lo_k = k - 1
    hi_m = m * 2 + 1
    hi_k = k - 1
    if frac == 0 and expb > 1:
        lo_m = m * 4 - 1
        lo_k = k - 2
    even = 0
    if (m & 1) == 0:
        even = 1
    __q_dec_from_mant(m, k, 12288, 12416)
    ve = wasm_load32s(12416)
    vst = wasm_load32(12420)
    __q_dec_from_mant(lo_m, lo_k, 12320, 12424)
    le = wasm_load32s(12424)
    lst = wasm_load32(12428)
    __q_dec_from_mant(hi_m, hi_k, 12352, 12432)
    he = wasm_load32s(12432)
    hst = wasm_load32(12436)
    chosen_len = 17
    ce = ve
    p = 1
    done = 0
    while p <= 17 and done == 0:
        i = 0
        while i < p:
            wasm_store8(12384 + i, wasm_load8(12288 + i))
            i += 1
        nxt = wasm_load8(12288 + p)
        rest = vst
        i = p + 1
        while i < 20:
            if wasm_load8(12288 + i) != 0:
                rest = 1
            i += 1
        inc = 0
        if nxt > 5:
            inc = 1
        if nxt == 5:
            if rest != 0 or (wasm_load8(12384 + p - 1) & 1) == 1:
                inc = 1
        ee = ve
        if inc == 1:
            i = p - 1
            while i >= 0 and wasm_load8(12384 + i) == 9:
                wasm_store8(12384 + i, 0)
                i -= 1
            if i < 0:
                i = p - 1
                while i >= 1:
                    wasm_store8(12384 + i, 0)
                    i -= 1
                wasm_store8(12384, 1)
                ee = ve + 1
            else:
                wasm_store8(12384 + i, wasm_load8(12384 + i) + 1)
        i = p
        while i < 20:
            wasm_store8(12384 + i, 0)
            i += 1
        cl = __q_cmp_dec(12384, p, ee, 12320, le, lst)
        ch = __q_cmp_dec(12384, p, ee, 12352, he, hst)
        okl = 0
        if cl > 0:
            okl = 1
        if cl == 0 and even == 1:
            okl = 1
        okh = 0
        if ch < 0:
            okh = 1
        if ch == 0 and even == 1:
            okh = 1
        if okl == 1 and okh == 1:
            chosen_len = p
            ce = ee
            done = 1
        else:
            p += 1
    ln = chosen_len
    while ln > 1 and wasm_load8(12384 + ln - 1) == 0:
        ln -= 1
    o = 12544
    if neg == 1:
        wasm_store8(o, 45)
        o += 1
    if ce >= 16 or ce < -4:
        wasm_store8(o, wasm_load8(12384) + 48)
        o += 1
        if ln > 1:
            wasm_store8(o, 46)
            o += 1
            i = 1
            while i < ln:
                wasm_store8(o, wasm_load8(12384 + i) + 48)
                o += 1
                i += 1
        wasm_store8(o, 101)
        o += 1
        ae = ce
        if ce >= 0:
            wasm_store8(o, 43)
        else:
            ae = 0 - ce
            wasm_store8(o, 45)
        o += 1
        if ae >= 100:
            wasm_store8(o, (ae // 100) + 48)
            o += 1
            ae = ae % 100
            wasm_store8(o, (ae // 10) + 48)
            o += 1
            wasm_store8(o, (ae % 10) + 48)
            o += 1
        elif ae >= 10:
            wasm_store8(o, (ae // 10) + 48)
            o += 1
            wasm_store8(o, (ae % 10) + 48)
            o += 1
        else:
            wasm_store8(o, 48)
            o += 1
            wasm_store8(o, ae + 48)
            o += 1
    elif ce >= 0:
        i = 0
        while i <= ce:
            d = 0
            if i < ln:
                d = wasm_load8(12384 + i)
            wasm_store8(o, d + 48)
            o += 1
            i += 1
        wasm_store8(o, 46)
        o += 1
        if ce + 1 < ln:
            i = ce + 1
            while i < ln:
                wasm_store8(o, wasm_load8(12384 + i) + 48)
                o += 1
                i += 1
        else:
            wasm_store8(o, 48)
            o += 1
    else:
        wasm_store8(o, 48)
        o += 1
        wasm_store8(o, 46)
        o += 1
        i = 0
        while i < 0 - ce - 1:
            wasm_store8(o, 48)
            o += 1
            i += 1
        i = 0
        while i < ln:
            wasm_store8(o, wasm_load8(12384 + i) + 48)
            o += 1
            i += 1
    return __q_str_copy(12544, o - 12544)
"###;
