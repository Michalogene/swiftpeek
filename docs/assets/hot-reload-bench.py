"""Time from saving a Swift file to the change being visible on screen (docs/performance.md, Windows only).
Usage: python -I hot-reload-bench.py <swiftpeek.exe> <file.swift> <edits>
The file must draw `Color(red: 1, green: 0, blue: 1)`. The script opens it in its own SwiftPeek window, rewrites that
color to cyan and back, and captures the window until the pixels change. It restores the file and closes the window."""
import ctypes as C, ctypes.wintypes as W, os, sys, time, subprocess, random, statistics, math
u, g = C.WinDLL('user32'), C.WinDLL('gdi32')
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
for f, r in ((u.GetDC, C.c_void_p), (g.CreateCompatibleDC, C.c_void_p), (g.CreateDIBSection, C.c_void_p)): f.restype = r
g.SelectObject.argtypes = [C.c_void_p]*2
g.BitBlt.argtypes = [C.c_void_p, C.c_int, C.c_int, C.c_int, C.c_int, C.c_void_p, C.c_int, C.c_int, W.DWORD]
g.CreateDIBSection.argtypes = [C.c_void_p, C.c_void_p, C.c_uint, C.c_void_p, C.c_void_p, W.DWORD]
g.CreateCompatibleDC.argtypes = [C.c_void_p]; u.GetDC.argtypes = [C.c_void_p]
exe, src, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
env = dict(os.environ, SWIFTPEEK_INSTANCE='bench-%d' % os.getpid())

def pids():
    out = subprocess.check_output(['tasklist', '/FI', 'IMAGENAME eq swiftpeek.exe', '/FO', 'CSV', '/NH'], text=True)
    return {int(l.split('","')[1]) for l in out.splitlines() if l.startswith('"swiftpeek')}

def windows(ps):
    found = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p))
        if p.value in ps and u.IsWindowVisible(h):
            r = W.RECT(); u.GetWindowRect(h, C.byref(r))
            if r.right - r.left > 150 and r.bottom - r.top > 300: found.append(r)
        return True
    u.EnumWindows(cb, 0)
    return found

class BMI(C.Structure):
    _fields_ = [('s', W.DWORD), ('w', W.LONG), ('h', W.LONG), ('p', W.WORD), ('bc', W.WORD), ('c', W.DWORD), ('rest', W.DWORD*6)]

original = open(src, encoding='utf-8').read()
MAGENTA, CYAN = 'Color(red: 1, green: 0, blue: 1)', 'Color(red: 0, green: 1, blue: 1)'
assert MAGENTA in original
before = pids()
subprocess.run([exe, src], env=env, check=True, capture_output=True)
try:
    for _ in range(100):
        time.sleep(0.1)
        w = windows(pids() - before)
        if w: break
    r = w[0]; width, height = r.right - r.left, r.bottom - r.top
    screen = u.GetDC(None); mem = g.CreateCompatibleDC(screen)
    info = BMI(40, width, -height, 1, 32, 0); bits = C.c_void_p()
    g.SelectObject(mem, g.CreateDIBSection(screen, C.byref(info), 0, C.byref(bits), None, 0))
    def seen():
        assert g.BitBlt(mem, 0, 0, width, height, screen, r.left, r.top, 0x00CC0020 | 0x40000000)
        b = C.string_at(bits, width*height*4)
        m = c = 0
        for i in range(0, len(b), 4*37):
            bl, gr, rd = b[i], b[i+1], b[i+2]
            if bl > 200 and rd > 200 and gr < 70: m += 1
            elif bl > 200 and gr > 200 and rd < 130: c += 1
        return m, c
    def wait(want):
        t0 = time.perf_counter()
        while time.perf_counter() - t0 < 5:
            m, c = seen()
            if (m if want == 0 else c) > 50 and (c if want == 0 else m) < 10: return True
        return False
    assert wait(0), ('first frame not seen', seen())
    time.sleep(1)
    samples, caps = [], []
    for k in range(n + 1):
        want = 1 if k % 2 == 0 else 0
        time.sleep(random.uniform(0.6, 1.0))
        a = time.perf_counter(); seen(); caps.append((time.perf_counter() - a)*1000)
        text = original.replace(MAGENTA, CYAN) if want else original
        t = time.perf_counter()
        with open(src, 'w', encoding='utf-8') as f: f.write(text)
        ok = wait(want); dt = (time.perf_counter() - t)*1000
        assert ok, ('timeout at edit', k, seen())
        if k: samples.append(dt)
    s = sorted(samples)
    print('window %dx%d  n=%d  median %.1f  p95 %.1f  min %.1f  max %.1f ms  (one capture+scan: %.1f ms)' % (
        width, height, n, statistics.median(s), s[math.ceil(.95*n)-1], s[0], s[-1], statistics.median(caps)))
    print(' '.join('%.0f' % x for x in samples))
finally:
    subprocess.run([exe, 'quit'], env=env, capture_output=True)
    open(src, 'w', encoding='utf-8').write(original)
