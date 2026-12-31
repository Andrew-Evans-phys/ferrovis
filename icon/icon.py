"""Draws the app icon: a block with a ball cut out, wrapped in the contour lines of f.

Makes icon.png for the window and, on a Mac, icon.icns for the app in Finder.
Run it from this folder: python3 icon.py (needs numpy, scipy and pillow).
"""
import shutil
import subprocess
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter
from scipy.ndimage import distance_transform_edt as edt
N = 2048
RIVER = [(-1, 0x3A93D6), (-1/3, 0x2FC79A), (1/3, 0xF5EC6E), (1, 0xE8743B)]
def river(v):
    c = np.array([[(h >> s & 255)/255 for s in (16, 8, 0)] for _, h in RIVER])
    return np.stack([np.interp(v, [s for s, _ in RIVER], c[:, i]) for i in range(3)], -1)
def smooth(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1); return t*t*(3-2*t)
def unit(v): return np.array(v, float)/np.linalg.norm(v)

def draw(freq=1.4, phase=(.3, .4, .2), wobble=.3, reach=2.0, levels=6, width=.023, fill=.45, glow=.4,
         view=(1, -1, .8), scale=1.85, ball=1.3, center=(1, -1, 1)):
    back = unit(view); right = unit(np.cross([0, 0, 1], back)); up = np.cross(back, right)
    tile = 824/1024
    u = (np.arange(N)+.5)/N*2-1
    X, Y = np.meshgrid(u, -u); X = X/tile*scale; Y = Y/tile*scale
    Y = Y + .02*scale
    o = X[..., None]*right + Y[..., None]*up + 10*back
    d = -back
    with np.errstate(all="ignore"):
        a1, a2 = (-1-o)/d, (1-o)/d
        near, far = np.minimum(a1, a2), np.maximum(a1, a2)
        t0, t1 = near.max(-1), far.min(-1); hit = t0 < t1
        axis = near.argmax(-1); part = (axis+1)*hit
        n = np.eye(3)[axis]*-np.sign(d)
        t = t0.copy()
        c = np.array(center, float); q = o-c
        b = q@d; D = b*b-((q*q).sum(-1)-ball**2); s = np.sqrt(np.maximum(D, 0))
        inside = hit & (D > 0) & (t0 > -b-s) & (t0 < -b+s)
        t = np.where(inside, -b+s, t0); gone = inside & (t > t1)
        p = o+t[..., None]*d
        n = np.where(inside[..., None], (c-p)/ball, n)
        part = np.where(inside, 4, part); part = np.where(gone, 0, part); hit = hit & ~gone
    # f peaks at the bottom of the hollow and falls away from it, with a little wave on top.
    low = np.array(center)-ball*back
    def value(p):
        q = p-low; w = np.pi*freq/2
        x, y, z = (w*p[..., i]+phase[i] for i in range(3))
        r = np.sqrt((q*q).sum(-1)+.02)
        return 1.05-2*r/reach+wobble*(np.sin(x)*np.cos(y)+np.sin(y)*np.cos(z)+np.sin(z)*np.cos(x))
    f = value(p)
    g = np.stack([(value(p+h)-value(p-h))/2e-4 for h in np.eye(3)*1e-4], -1)
    nd = n@d; nd = np.where(np.abs(nd) < .05, -.05, nd)
    slope = [g@e-(g@d)*(n@e)/nd for e in (right, up)]
    slope = np.hypot(*slope)+1e-6
    step = 2/levels; k = (f+1)/step-.5; off = np.abs(k-np.round(k))*step
    dist = off/slope/scale          # in halves of the tile
    aa = 2/N
    line = (1-smooth(width-aa, width+aa, dist))*hit
    at = (np.round(k)+.5)*step-1
    level = np.floor(k+.5)*step-1
    shade = .55+.45*np.clip(n@unit((.35, -.6, 1)), 0, 1)
    shade = np.where(part == 4, .35+.9*np.clip(n@unit((.2, .5, 1)), 0, 1), shade)
    shade = np.where(part == 3, 1.25, shade)
    img = np.zeros((N, N, 3))
    yy = (np.arange(N)/N)[:, None, None]
    img[:] = np.array([.085, .1, .17])*(1-yy)+np.array([.022, .026, .05])*yy
    body = river(level)*fill*shade[..., None]+np.array([.012, .018, .035])
    img = np.where(hit[..., None], body, img)
    edge = np.zeros((N, N), bool)
    edge[:, 1:] |= part[:, 1:] != part[:, :-1]; edge[1:] |= part[1:] != part[:-1]
    e = edt(~edge)*2/N/tile; ew = width*.62
    rim = 1-smooth(ew-aa, ew+aa, e)
    ink = river(at)*line[..., None]*(1-rim[..., None])+np.array([.93, .97, 1])*rim[..., None]
    a = np.maximum(line, rim)[..., None]
    img = img*(1-a)+ink
    def blur(m, r):
        m = Image.fromarray((np.clip(m, 0, 1)*255).astype("uint8")).resize((512, 512), Image.BOX)
        return np.asarray(m.filter(ImageFilter.GaussianBlur(r)).resize((N, N), Image.BICUBIC))/255
    img = img+glow*(.5*blur(ink, 5)+.6*blur(ink, 18))
    # The tile: the Mac's rounded square, with its margin.
    corner = .45*tile
    q = np.maximum(np.stack(np.broadcast_arrays(np.abs(u[None]), np.abs(u[:, None])), -1)-(tile-corner), 0)
    r = (q[..., 0]**2.4+q[..., 1]**2.4)**(1/2.4)-corner
    alpha = 1-smooth(-aa, aa, r)
    out = np.dstack([np.clip(img, 0, 1), alpha])
    return Image.fromarray((out*255+.5).astype("uint8"), "RGBA")

def main():
    icon = draw()
    size = lambda n: icon.resize((n, n), Image.LANCZOS)
    size(512).save("icon.png", optimize=True)
    if shutil.which("iconutil"):
        with tempfile.TemporaryDirectory() as folder:
            icons = Path(folder, "icon.iconset")
            icons.mkdir()
            for n in (16, 32, 128, 256, 512):
                size(n).save(icons/f"icon_{n}x{n}.png")
                size(2*n).save(icons/f"icon_{n}x{n}@2x.png")
            subprocess.run(["iconutil", "-c", "icns", icons, "-o", "icon.icns"], check=True)

if __name__ == "__main__":
    main()
