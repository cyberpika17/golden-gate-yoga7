"""Write be/regs.rs: every Linux rtw89 constant the RTL8922AE port names,
computed from the pinned headers. usage: gen_be_regs.py LINUX_RTW89_DIR BE_DIR"""
import re, sys, pathlib
linux, be = map(pathlib.Path, sys.argv[1:3])
defs = {}
for h in ["reg.h", "mac.h", "phy.h", "pci.h", "txrx.h", "fw.h", "core.h", "coex.h", "efuse.h", "efuse.c", "mac_be.c", "rtw8922a.h", "rtw8922a.c"]:
    text = (linux / h).read_text()
    lines = text.split("\n")
    i = 0
    while i < len(lines):
        start, l = i, lines[i]
        while l.endswith("\\") and i + 1 < len(lines):
            i += 1
            l = l[:-1] + " " + lines[i]
        i += 1
        m = re.match(r"\s*#define\s+([A-Za-z_]\w*)\s+(.+)$", l)
        if m:
            defs.setdefault(m[1], (re.sub(r"/\*.*?\*/", "", m[2]).strip(), f"{h}:{start+1}"))
        m = re.match(r"\s*([A-Z][A-Z0-9_]*)\s*=\s*([^,]+),", l)  # an enum's explicit value
        if m:
            defs.setdefault(m[1], (m[2].strip(), f"{h}:{start+1}"))
def ev(name, seen=()):
    if name in seen or name not in defs: raise KeyError(name)
    e = defs[name][0]
    e = re.sub(r"\b(0x[0-9A-Fa-f]+|\d+)[uUlL]+\b", r"\1", e)
    env = {"BIT": lambda n: 1 << n, "GENMASK": lambda h, l: ((1 << (h - l + 1)) - 1) << l}
    def r(m):
        return m[0] if m[0] in env else str(ev(m[0], seen + (name,)))
    e = re.sub(r"\b[A-Za-z_]\w*\b", r, e)
    return eval(e, {"__builtins__": {}}, env) & 0xFFFFFFFF
used = set()
for f in sorted(be.glob("**/*.rs")):
    if f.name == "regs.rs": continue
    body = re.sub(r"//.*", "", f.read_text())
    local = set(re.findall(r"\bconst ([A-Z]\w*)", body))
    if "regs::*" in body:  # other constants, by the headers' own names
        used |= {n for n in set(re.findall(r"\b[A-Z][A-Z0-9_]{3,}\b", body)) - local if n in defs}
    used |= set(re.findall(r"\b((?:R|B|S|XTAL_SI|WLAN_FSM|MAC_AX|RR|MASK)_[A-Z0-9][A-Z0-9_]*|RFREG_MASK|MASK[A-Z]+[0-9]*)\b", body)) - local
out, missing = [], []
for n in sorted(used):
    try: v = ev(n)
    except (KeyError, SyntaxError, NameError, TypeError): missing.append(n); continue
    out.append(f"/// `{defs[n][1]}`.\npub const {n}: u32 = {v:#x};")
if missing: sys.exit("not in the headers: " + " ".join(missing))
(be / "regs.rs").write_text("""// SPDX-License-Identifier: GPL-2.0 OR BSD-3-Clause
// Copyright(c) 2019-2023  Realtek Corporation
//! The registers, fields and values the RTL8922AE's steps name, each computed
//! from the pinned rtw89 header line it cites rather than typed by hand.

""" + "\n".join(out) + "\n")
print(len(out), "constants")
