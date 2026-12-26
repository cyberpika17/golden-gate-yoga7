"""usage: python3 -I efi_check.py OFFICIAL.efi [BUILT.efi]; read-only comparison of two boot files"""
import sys, hashlib, struct
MARKS = {"mount interface": b"STELA-MOUNT-IF\0\x01", "host firmware": b"STELA-HOST-FIRMWARE\0\x04"}
WORDS = [b"8922", b"rtw8922a_fw-4.bin", b"rtl8922au_fw.bin", b"BUNDLE BUILT IN", b"amdgpu", b"RADV", b"i915",
         b"NVK", b"StelaGPU.bundle", b"gc_11_5", b"0.6.7"]
def sections(d):
    pe = struct.unpack_from("<I", d, 0x3c)[0]
    n, opt = struct.unpack_from("<H", d, pe + 6)[0], struct.unpack_from("<H", d, pe + 20)[0]
    print("  PE", d[pe:pe+4] == b"PE\0\0", "machine", hex(struct.unpack_from("<H", d, pe + 4)[0]),
          "subsystem", struct.unpack_from("<H", d, pe + 24 + 68)[0])
    for i in range(n):
        o = pe + 24 + opt + 40 * i
        print("   ", d[o:o+8].rstrip(b"\0").decode("latin1"), struct.unpack_from("<I", d, o + 16)[0])
for path in sys.argv[1:]:
    d = open(path, "rb").read()
    print("==", path, len(d), "bytes, MZ", d[:2] == b"MZ", "SHA-256", hashlib.sha256(d).hexdigest())
    sections(d)
    for name, m in MARKS.items():
        at, found = d.find(m), []
        while at >= 0:
            found.append(d[at + len(m):at + len(m) + 32].hex()); at = d.find(m, at + 1)
        print("  ", name, len(found), found)
    print("  ", {w.decode(): d.count(w) for w in WORDS})
