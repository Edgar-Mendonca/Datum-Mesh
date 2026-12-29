"""A study by script: the same cantilever at four lengths, each saved and the four solved as a
job queue (two at once), the tip deflections in a table. Run with any Python 3."""

import os
import tempfile

import datum_mesh as dm
from datum_mesh import ops

P = 1000.0
folder = tempfile.mkdtemp(prefix="datum-mesh-")
files = []
with dm.Session() as s:
    for length in (2.0, 3.0, 4.0, 5.0):
        s.new(analysis="frame")
        s.apply(ops.member([0, 0], [length, 0]))
        s.apply(ops.support(s.node_at(0, 0), "fixed"), ops.force(s.node_at(length, 0), fy=-P))
        f = os.path.join(folder, f"cantilever {length:g} m.dmesh")
        s.save(f)
        files.append(f)
    out = s.batch(files, parallel=2)

print(f"{'Job':<22}{'State':<8}{'Time':>9}{'Tip (mm)':>12}")
for j in out["jobs"]:
    tip = j.get("summary", {}).get("largest_movement_m")
    print(f"{j['name']:<22}{j['state']:<8}{j['seconds'] or 0:>8.3f}s{tip * 1e3 if tip is not None else float('nan'):>12.4f}")
print(f"{out['done']} done, {out['failed']} failed; the files are in {folder}")
