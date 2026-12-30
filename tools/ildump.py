"""Tiny CLI tool: dump .NET metadata + IL of a managed PE (used to reverse engineer
MIDI Mixer Core.dll). Not part of the Rust build."""
import struct, sys

path = sys.argv[1]
data = open(path, 'rb').read()
pe = struct.unpack_from('<I', data, 0x3c)[0]
machine, nsec = struct.unpack_from('<HH', data, pe + 4)
opt_size = struct.unpack_from('<H', data, pe + 20)[0]
opt = pe + 24
sects = opt + opt_size
secs = []
for i in range(nsec):
    off = sects + i * 40
    name = data[off:off + 8].rstrip(b'\0').decode('latin1')
    vsize, vaddr, rsize, rptr = struct.unpack_from('<IIII', data, off + 8)
    secs.append((name, vaddr, vsize, rptr, rsize))


def rva2off(rva):
    for name, vaddr, vsize, rptr, rsize in secs:
        if vaddr <= rva < vaddr + max(vsize, rsize):
            return rptr + (rva - vaddr)
    raise ValueError(hex(rva))


cli = struct.unpack_from('<I', data, opt + 208)[0]
cli_off = rva2off(cli)
meta_rva, meta_size = struct.unpack_from('<II', data, cli_off + 8)
meta = rva2off(meta_rva)
ver_len = struct.unpack_from('<I', data, meta + 12)[0]
nstreams = struct.unpack_from('<H', data, meta + 16 + ver_len + 2)[0]
p = meta + 16 + ver_len + 4
streams = []
for i in range(nstreams):
    off, size = struct.unpack_from('<II', data, p)
    name = data[p + 8:p + 8 + 32].split(b'\0')[0].decode()
    p += 8 + ((len(name) + 1 + 3) // 4) * 4
    streams.append((name, meta + off, size))
H = {n: (o, s) for n, o, s in streams}

tbl_off, tbl_size = H['#~']
heap_sizes = data[tbl_off + 6]
str_idx = 4 if heap_sizes & 1 else 2
guid_idx = 4 if heap_sizes & 2 else 2
blob_idx = 4 if heap_sizes & 4 else 2
valid = struct.unpack_from('<Q', data, tbl_off + 8)[0]
rows = {}
pos = tbl_off + 24
for t in range(64):
    if valid & (1 << t):
        rows[t] = struct.unpack_from('<I', data, pos)[0]
        pos += 4
tbl_data = pos

# table schemas: list of column kinds per table
# kinds: 'u8','u16','u32', (idx, table)->coded index or heap index: 'str','blob','guid'
CODED = {
    'TypeDefOrRef': (2, [0x02, 0x01, 0x1b]),
    'HasConstant': (2, [0x04, 0x08, 0x17]),
    'HasCustomAttribute': (5, [0x06, 0x04, 0x01, 0x02, 0x08, 0x09, 0x0a, 0x00, 0x0e, 0x17, 0x14, 0x11, 0x1a, 0x1b, 0x20, 0x23, 0x26, 0x27, 0x28, 0x2a, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35]),
    'HasFieldMarshal': (1, [0x04, 0x08]),
    'HasDeclSecurity': (2, [0x02, 0x06, 0x20]),
    'MemberRefParent': (3, [0x02, 0x01, 0x1a, 0x06, 0x1b]),
    'HasSemantics': (1, [0x14, 0x17]),
    'MethodDefOrRef': (1, [0x06, 0x0a]),
    'MemberForwarded': (1, [0x04, 0x06]),
    'Implementation': (2, [0x26, 0x23, 0x27]),
    'CustomAttributeType': (3, [0xff, 0xff, 0x06, 0x0a, 0xff]),
    'ResolutionScope': (2, [0x00, 0x1a, 0x23, 0x01]),
    'TypeOrMethodDef': (1, [0x02, 0x06]),
}
SCHEMA = {
    0x00: ['u16', 'str', 'guid', 'guid', 'guid'],
    0x01: ['ResolutionScope', 'str', 'str'],
    0x02: ['u32', 'str', 'str', 'TypeDefOrRef', ('idx', 0x04), ('idx', 0x06)],
    0x03: [('idx', 0x04)],
    0x04: ['u16', 'str', 'blob'],
    0x06: ['u32', 'u16', 'u16', 'str', 'blob', ('idx', 0x08)],
    0x08: ['u16', 'u16', 'str'],
    0x09: [('idx', 0x02), 'TypeDefOrRef'],
    0x0a: ['MemberRefParent', 'str', 'blob'],
    0x0b: ['u16', 'HasConstant', 'blob'],
    0x0c: ['HasCustomAttribute', 'CustomAttributeType', 'blob'],
    0x0d: ['HasFieldMarshal', 'blob'],
    0x0e: ['u16', 'u32', ('idx', 0x02)],
    0x0f: ['u16', 'u32', ('idx', 0x02)],
    0x10: ['u32', ('idx', 0x04)],
    0x11: ['blob'],
    0x12: [('idx', 0x02), ('idx', 0x14)],
    0x13: [('idx', 0x14)],
    0x14: ['u16', 'str', 'TypeDefOrRef'],
    0x15: [('idx', 0x02), ('idx', 0x17)],
    0x16: [('idx', 0x17)],
    0x17: ['u16', 'str', 'blob'],
    0x18: ['u16', ('idx', 0x06), 'HasSemantics'],
    0x19: [('idx', 0x02), 'MethodDefOrRef', 'MethodDefOrRef'],
    0x1a: ['str'],
    0x1b: ['blob'],
    0x1c: ['u16', 'MemberForwarded', 'str', ('idx', 0x1a)],
    0x1d: ['u32', ('idx', 0x04)],
    0x1e: ['u16', 'u8', 'u8', 'u8', 'u8'],
    0x1f: [],
    0x20: ['u32', 'u16', 'u16', 'u16', 'u16', 'u32', 'blob', 'str', 'str'],
    0x21: [],
    0x22: [],
    0x23: ['u16', 'u16', 'u16', 'u16', 'u32', 'blob', 'str', 'str', 'blob'],
    0x24: [],
    0x25: [],
    0x26: ['u32'],
    0x27: [],
    0x28: [],
    0x29: [('idx', 0x02), ('idx', 0x02)],
    0x2a: ['u16', 'u16', 'TypeOrMethodDef', 'str'],
    0x2b: ['MethodDefOrRef', 'blob'],
    0x2c: ['u16', 'MemberForwarded'],
    0x2d: [],
    0x2e: [],
    0x2f: [],
    0x30: [],
    0x31: [],
    0x32: [],
    0x33: [],
    0x34: [],
}


def col_size(c):
    if c in ('u8', 'u16', 'u32'):
        return {'u8': 1, 'u16': 2, 'u32': 4}[c]
    if c == 'str':
        return str_idx
    if c == 'blob':
        return blob_idx
    if c == 'guid':
        return guid_idx
    if isinstance(c, tuple):
        return 2 if rows.get(c[1], 0) < 65536 else 4
    bits, tables = CODED[c]
    mx = max(rows.get(t, 0) for t in tables if t != 0xff)
    return 2 if mx < (1 << (16 - bits)) else 4


def read_col(c, o):
    if c == 'u8':
        return data[o], 1
    if c == 'u16':
        return struct.unpack_from('<H', data, o)[0], 2
    if c == 'u32':
        return struct.unpack_from('<I', data, o)[0], 4
    size = col_size(c)
    v = struct.unpack_from('<H' if size == 2 else '<I', data, o)[0]
    return v, size


TABLES = {}
o = tbl_data
for t in range(64):
    if t not in rows:
        continue
    schema = SCHEMA.get(t)
    if schema is None:
        print('unknown table', hex(t), file=sys.stderr)
        break
    table = []
    for r in range(rows[t]):
        row = []
        for c in schema:
            v, sz = read_col(c, o)
            row.append(v)
            o += sz
        table.append(row)
    TABLES[t] = table

strs_off, strs_size = H['#Strings']


def get_str(idx):
    if idx == 0:
        return ''
    end = data.index(b'\0', strs_off + idx)
    return data[strs_off + idx:end].decode('utf-8', 'replace')


blob_off, blob_size = H['#Blob']


def get_blob(idx):
    if idx == 0:
        return b''
    p = blob_off + idx
    b = data[p]
    if b & 0x80 == 0:
        l, p = b, p + 1
    elif b & 0xC0 == 0x80:
        l, p = ((b & 0x3f) << 8) | data[p + 1], p + 2
    else:
        l, p = ((b & 0x1f) << 24) | (data[p + 1] << 16) | (data[p + 2] << 8) | data[p + 3], p + 4
    return data[p:p + l]


def coded_decode(kind, value):
    bits, tables = CODED[kind]
    tag = value & ((1 << bits) - 1)
    idx = value >> bits
    if tag >= len(tables) or tables[tag] == 0xff:
        return (None, idx)
    return (tables[tag], idx)


# Build names
typedefs = TABLES[0x02]
methods = TABLES[0x06]
memberrefs = TABLES[0x0a]
typerefs = TABLES[0x01]
typespecs = TABLES.get(0x1b, [])
methodspecs = TABLES.get(0x2b, [])

typedef_names = {}
for i, r in enumerate(typedefs):
    typedef_names[i + 1] = (r[1], r[2], get_str(r[2]))   # (namespace, name)
method_names = {}
for i, r in enumerate(methods):
    method_names[i + 1] = get_str(r[3])
memberref_names = {}
for i, r in enumerate(memberrefs):
    memberref_names[i + 1] = get_str(r[1])


def typename(tok):
    table, idx = tok >> 24, tok & 0xffffff
    if table == 0x01 and idx <= len(typerefs):
        r = typerefs[idx - 1]
        return (get_str(r[0]) + '.' if get_str(r[0]) else '') + get_str(r[1])
    if table == 0x02 and idx <= len(typedefs):
        ns, nm = get_str(typedefs[idx - 1][1]), get_str(typedefs[idx - 1][2])
        return (ns + '.' if ns else '') + nm
    if table == 0x1b and idx <= len(typespecs):
        return 'TypeSpec(0x%x)' % idx
    return 'Type(0x%x)' % tok


fields = TABLES[0x04]
field_names = {}
for i, r in enumerate(fields):
    field_names[i + 1] = get_str(r[1])


def field_type_name(fid):
    for ti, r in enumerate(typedefs):
        # FieldList is column 4, next TypeDef's FieldList is the end
        start = r[4]
        end = typedefs[ti + 1][4] if ti + 1 < len(typedefs) else len(fields) + 1
        if start <= fid < end:
            return typename(0x02000000 | (ti + 1))
    return '?'


def tok_name(tok):
    table, idx = tok >> 24, tok & 0xffffff
    if table == 0x06:
        mt = method_type.get(idx, '?') if 'method_type' in globals() else '?'
        return '%s::%s' % (mt, method_names.get(idx, '?'))
    if table == 0x0a:
        if idx <= len(memberrefs):
            r = memberrefs[idx - 1]
            parent = coded_decode('MemberRefParent', r[0])
            return 'MemberRef %s::%s' % (typename((parent[0] << 24) | parent[1]) if parent[0] else '?', memberref_names.get(idx, '?'))
        return 'MemberRef %d' % idx
    if table == 0x04:
        return '%s::%s' % (field_type_name(idx), field_names.get(idx, '?'))
    if table == 0x70:
        # user string
        p = H['#US'][0] + idx
        b = data[p]
        if b & 0x80 == 0:
            l, p = b, p + 1
        elif b & 0xC0 == 0x80:
            l, p = ((b & 0x3f) << 8) | data[p + 1], p + 2
        else:
            l, p = ((b & 0x1f) << 24) | (data[p + 1] << 16) | (data[p + 2] << 8) | data[p + 3], p + 4
        return 'UserString %r' % data[p:p + max(0, l - 1)].decode('utf-16le', 'replace')
    if table == 0x01:
        return 'TypeRef ' + typename(tok)
    if table == 0x02:
        return 'TypeDef ' + typename(tok)
    if table == 0x1b:
        return 'TypeSpec 0x%x' % idx
    if table == 0x2b:
        return 'MethodSpec %d' % idx
    return 'Token 0x%08x' % tok


# CIL opcodes
ONE = {
    0x00: 'nop', 0x01: 'break', 0x02: 'ldarg.0', 0x03: 'ldarg.1', 0x04: 'ldarg.2', 0x05: 'ldarg.3',
    0x06: 'ldloc.0', 0x07: 'ldloc.1', 0x08: 'ldloc.2', 0x09: 'ldloc.3', 0x0a: 'stloc.0', 0x0b: 'stloc.1',
    0x0c: 'stloc.2', 0x0d: 'stloc.3', 0x0e: 'ldarg.s', 0x0f: 'ldarga.s', 0x10: 'starg.s', 0x11: 'ldloc.s',
    0x12: 'ldloca.s', 0x13: 'stloc.s', 0x14: 'ldnull', 0x15: 'ldc.i4.m1', 0x16: 'ldc.i4.0', 0x17: 'ldc.i4.1',
    0x18: 'ldc.i4.2', 0x19: 'ldc.i4.3', 0x1a: 'ldc.i4.4', 0x1b: 'ldc.i4.5', 0x1c: 'ldc.i4.6', 0x1d: 'ldc.i4.7',
    0x1e: 'ldc.i4.8', 0x1f: 'ldc.i4.s', 0x20: 'ldc.i4', 0x21: 'ldc.i8', 0x22: 'ldc.r4', 0x23: 'ldc.r8',
    0x25: 'dup', 0x26: 'pop', 0x27: 'jmp', 0x28: 'call', 0x29: 'calli', 0x2a: 'ret', 0x2b: 'br.s',
    0x2c: 'brfalse.s', 0x2d: 'brtrue.s', 0x2e: 'beq.s', 0x2f: 'bge.s', 0x30: 'bgt.s', 0x31: 'ble.s',
    0x32: 'blt.s', 0x33: 'bne.un.s', 0x34: 'bge.un.s', 0x35: 'bgt.un.s', 0x36: 'ble.un.s', 0x37: 'blt.un.s',
    0x38: 'br', 0x39: 'brfalse', 0x3a: 'brtrue', 0x3b: 'beq', 0x3c: 'bge', 0x3d: 'bgt', 0x3e: 'ble',
    0x3f: 'blt', 0x40: 'bne.un', 0x41: 'bge.un', 0x42: 'bgt.un', 0x43: 'ble.un', 0x44: 'blt.un', 0x45: 'switch',
    0x46: 'ldind.i1', 0x47: 'ldind.u1', 0x48: 'ldind.i2', 0x49: 'ldind.u2', 0x4a: 'ldind.i4',
    0x4b: 'ldind.u4', 0x4c: 'ldind.i8', 0x4d: 'ldind.i', 0x4e: 'ldind.r4', 0x4f: 'ldind.r8',
    0x50: 'ldind.ref', 0x51: 'stind.ref', 0x52: 'stind.i1', 0x53: 'stind.i2', 0x54: 'stind.i4',
    0x55: 'stind.i8', 0x56: 'stind.r4', 0x57: 'stind.r8', 0x58: 'add', 0x59: 'sub', 0x5a: 'mul',
    0x5b: 'div', 0x5c: 'div.un', 0x5d: 'rem', 0x5e: 'rem.un', 0x5f: 'and', 0x60: 'or', 0x61: 'xor',
    0x62: 'shl', 0x63: 'shr', 0x64: 'shr.un', 0x65: 'neg', 0x66: 'not', 0x67: 'conv.i1', 0x68: 'conv.i2',
    0x69: 'conv.i4', 0x6a: 'conv.i8', 0x6b: 'conv.r4', 0x6c: 'conv.r8', 0x6d: 'conv.u4', 0x6e: 'conv.u8',
    0x6f: 'callvirt', 0x70: 'cpobj', 0x71: 'ldobj', 0x72: 'ldstr', 0x73: 'newobj', 0x74: 'castclass',
    0x75: 'isinst', 0x76: 'conv.r.un', 0x79: 'unbox', 0x7a: 'throw', 0x7b: 'ldfld', 0x7c: 'ldflda',
    0x7d: 'stfld', 0x7e: 'ldsfld', 0x7f: 'ldsflda', 0x80: 'stsfld', 0x81: 'stobj', 0x82: 'conv.ovf.i1.un',
    0x83: 'conv.ovf.i1', 0x84: 'conv.ovf.i2', 0x85: 'conv.ovf.i2.un', 0x86: 'conv.ovf.i4',
    0x87: 'conv.ovf.i4.un', 0x88: 'conv.ovf.i8', 0x89: 'conv.ovf.i8.un', 0x8a: 'conv.ovf.u1',
    0x8b: 'conv.ovf.u1.un', 0x8c: 'conv.ovf.u2', 0x8d: 'conv.ovf.u2.un', 0x8e: 'conv.ovf.u4',
    0x8f: 'conv.ovf.u4.un', 0x90: 'conv.ovf.u8', 0x91: 'conv.ovf.u8.un', 0x92: 'conv.ovf.i',
    0x93: 'conv.ovf.i.un', 0x94: 'conv.ovf.u', 0x95: 'conv.ovf.u.un', 0x96: 'box', 0x97: 'newarr',
    0x98: 'ldlen', 0x99: 'ldelema', 0x9a: 'ldelem.i1', 0x9b: 'ldelem.u1', 0x9c: 'ldelem.i2',
    0x9d: 'ldelem.u2', 0x9e: 'ldelem.i4', 0x9f: 'ldelem.u4', 0xa0: 'ldelem.i8', 0xa1: 'ldelem.i',
    0xa2: 'ldelem.r4', 0xa3: 'ldelem.r8', 0xa4: 'ldelem.ref', 0xa5: 'stelem.i', 0xa6: 'stelem.i1',
    0xa7: 'stelem.i2', 0xa8: 'stelem.i4', 0xa9: 'stelem.i8', 0xaa: 'stelem.r4', 0xab: 'stelem.r8',
    0xac: 'stelem.ref', 0xad: 'ldelem', 0xae: 'stelem', 0xaf: 'unbox.any', 0xb3: 'conv.i', 0xb4: 'conv.u',
    0xb5: 'conv.i1', 0xb6: 'conv.i2', 0xb7: 'conv.i4', 0xb8: 'conv.i8', 0xb9: 'conv.r4', 0xba: 'conv.r8',
    0xbb: 'conv.u4', 0xbc: 'conv.u8', 0xc2: 'refanyval', 0xc3: 'ckfinite', 0xc6: 'mkrefany',
    0xd0: 'ldtoken', 0xd1: 'conv.u2', 0xd2: 'conv.u1', 0xd3: 'conv.i', 0xd4: 'conv.ovf.i',
    0xd5: 'conv.ovf.i.un', 0xd6: 'add.ovf', 0xd7: 'add.ovf.un', 0xd8: 'mul.ovf', 0xd9: 'mul.ovf.un',
    0xda: 'sub.ovf', 0xdb: 'sub.ovf.un', 0xdc: 'endfinally', 0xdd: 'leave', 0xde: 'leave.s',
    0xdf: 'stind.i', 0xe0: 'conv.u',
}
TWO = {
    0x09: 'ldarg', 0x0a: 'ldarga', 0x0b: 'starg', 0x0c: 'ldloc', 0x0d: 'ldloca', 0x0e: 'stloc',
    0x0f: 'localloc', 0x11: 'endfilter', 0x12: 'unaligned.', 0x13: 'volatile.', 0x14: 'tail.',
    0x15: 'initobj', 0x16: 'constrained.', 0x17: 'cpblk', 0x18: 'initblk', 0x19: 'no.', 0x1a: 'rethrow',
    0x1c: 'sizeof', 0x1d: 'refanytype', 0x1e: 'readonly.',
}
for k, v in {0x72: 'ldstr'}.items():
    pass


def decode_method(rva):
    if rva == 0:
        return []
    off = rva2off(rva)
    b0 = data[off]
    if b0 & 3 == 2:
        code_size = b0 >> 2
        code = data[off + 1:off + 1 + code_size]
        return code
    if b0 & 3 == 3:
        flags_size = struct.unpack_from('<H', data, off)[0]
        hdr_size = (flags_size >> 12) * 4
        code_size = struct.unpack_from('<I', data, off + 4)[0]
        code = data[off + hdr_size:off + hdr_size + code_size]
        return code
    return b''


def disasm(code, base_off=0):
    out = []
    i = 0
    while i < len(code):
        start = i
        try:
            text, i = _disasm_one(code, i)
        except Exception as e:
            out.append('%04x: <decode error %s> remaining=%s' % (start, e, code[start:start + 16].hex()))
            break
        out.append(text)
    return out


def _disasm_one(code, i):
    start = i
    op = code[i]
    if op == 0xfe:
        op2 = code[i + 1]
        i += 2
        name = TWO.get(op2, 'fe.%02x' % op2)
        if name in ('ldarg', 'ldarga', 'starg', 'ldloc', 'ldloca', 'stloc'):
            v = struct.unpack_from('<H', code, i)[0]; i += 2
            return '%04x: %s %d' % (start, name, v), i
        if name in ('initobj', 'constrained.', 'sizeof'):
            v = struct.unpack_from('<I', code, i)[0]; i += 4
            return '%04x: %s %s' % (start, name, tok_name(v)), i
        return '%04x: %s' % (start, name), i
    name = ONE.get(op, 'op_%02x' % op)
    i += 1
    if op in (0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x1f):
        v = struct.unpack_from('<b' if op in (0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13) else '<B', code, i)[0]; i += 1
        return '%04x: %s %d' % (start, name, v), i
    if op == 0x20:
        v = struct.unpack_from('<i', code, i)[0]; i += 4
        return '%04x: %s %d' % (start, name, v), i
    if op == 0x21:
        v = struct.unpack_from('<q', code, i)[0]; i += 8
        return '%04x: %s %d' % (start, name, v), i
    if op == 0x22:
        v = struct.unpack_from('<f', code, i)[0]; i += 4
        return '%04x: %s %s' % (start, name, v), i
    if op == 0x23:
        v = struct.unpack_from('<d', code, i)[0]; i += 8
        return '%04x: %s %s' % (start, name, v), i
    if op in (0x28, 0x29, 0x6f, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x79, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0x81, 0x8c, 0x8d, 0x8e, 0x8f, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xc2, 0xc6, 0xd0):
        v = struct.unpack_from('<I', code, i)[0]; i += 4
        return '%04x: %s %s' % (start, name, tok_name(v)), i
    if op in (0x27, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0xde):
        v = struct.unpack_from('<b', code, i)[0]; i += 1
        return '%04x: %s %+d (-> %04x)' % (start, name, v, i + v), i
    if op in (0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0xdd):
        v = struct.unpack_from('<i', code, i)[0]; i += 4
        return '%04x: %s %+d (-> %04x)' % (start, name, v, i + v), i
    if op == 0x45:
        cnt = struct.unpack_from('<I', code, i)[0]; i += 4
        targets = struct.unpack_from('<%dI' % cnt, code, i); i += 4 * cnt
        return '%04x: switch %d [%s]' % (start, cnt, ', '.join(str(t) for t in targets)), i
    return '%04x: %s' % (start, name), i

# CLI: ildump.py file.dll [type-filter]
type_filter = sys.argv[2] if len(sys.argv) > 2 else None

# map method -> declaring type
method_type = {}
for ti, r in enumerate(typedefs):
    start = r[5]
    end = typedefs[ti + 1][5] if ti + 1 < len(typedefs) else len(methods) + 1
    for mi in range(start, end):
        method_type[mi] = typename(0x02000000 | (ti + 1))

for mi, r in enumerate(methods):
    mid = mi + 1
    tname = method_type.get(mid, '?')
    mname = get_str(r[3])
    if type_filter and type_filter.lower() not in (tname + '::' + mname).lower():
        continue
    rva = r[0]
    code = decode_method(rva)
    print('\n==== %s::%s (token 0x06%06x, rva 0x%x, il %d bytes) ====' % (tname, mname, mid, rva, len(code)))
    for line in disasm(code):
        print('  ' + line)
