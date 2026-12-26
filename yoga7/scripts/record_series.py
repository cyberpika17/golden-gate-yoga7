"""Records, as xtask's fetch does, sources that are verified to be pin + Stela's series and clean."""
import subprocess, hashlib, pathlib, sys
B = pathlib.Path("/tmp/claude-501/boot-src")
def g(d, *a): return subprocess.run(["git", "-C", str(d), *a], capture_output=True, text=True, check=True).stdout
for n in ["linux", "mesa", "llvm", "libdrm", "xnu"]:
    d = B / "third_party" / n
    pin = g(B, "ls-files", "--stage", "--", f"third_party/{n}").split()[1]
    text = "".join(l + "\n" for l in (B / f"third_party/{n}.sparse").read_text().splitlines() if l and not l.startswith("#"))
    patches = sorted((B / "third_party/patches" / n).glob("*.patch"))
    head = g(d, "rev-parse", "HEAD").strip()
    dirty = g(d, "status", "--porcelain", "--untracked-files=no")
    ahead = int(g(d, "rev-list", "--count", f"{pin}..HEAD"))
    subjects = g(d, "log", "--reverse", "--format=%s", f"{pin}..HEAD").splitlines()
    ok = not dirty and ahead == len(patches) and (ahead or head == pin)
    print(n, "clean" if not dirty else "DIRTY " + dirty[:200], ahead, "commits", len(patches), "patches", "OK" if ok else "BAD")
    if not ok: sys.exit(1)
    h = hashlib.sha256(pin.encode()); h.update(text.encode())
    for p in patches:
        h.update(p.name.encode()); h.update(hashlib.sha256(p.read_bytes()).digest())
    gd = g(d, "rev-parse", "--absolute-git-dir").strip()
    pathlib.Path(gd, "stela-series").write_text(f"{h.hexdigest()} {head}\n")
