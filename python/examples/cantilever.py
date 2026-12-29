"""A cantilever built, solved and checked from Python: the tip moves PL³/3EI.

A beam 4 m long, fixed at one end, with 1 kN down at the other, in the blank frame's section and
material. Run it from Datum Mesh's Python panel, or with any Python 3: python cantilever.py
"""

import datum_mesh as dm
from datum_mesh import ops

P, L = 1000.0, 4.0


def run(s):
    """Build and solve the cantilever in session `s`; the tip deflection and PL³/3EI (m)."""
    s.new(analysis="frame")
    s.apply(ops.member([0.0, 0.0], [L, 0.0]))
    root, tip = s.node_at(0.0, 0.0), s.node_at(L, 0.0)
    s.apply(ops.support(root, "fixed"), ops.force(tip, fy=-P))
    r = s.solve()
    m = s.model()
    e = m["materials"][0]["e"]
    i = s.section_table(m["sections"][0]["shape"])["i"]
    return {"tip": r["largest_movement_m"], "expected": P * L ** 3 / (3 * e * i), "moment": r["members"]["largest_moment_Nm"], "imbalance": r["imbalance"]}


if __name__ == "__main__":
    with dm.Session() as s:
        a = run(s)
    print(f"Tip deflection {a['tip'] * 1e3:.6f} mm; PL³/3EI = {a['expected'] * 1e3:.6f} mm")
    print(f"Moment at the root {a['moment'] / 1e3:.3f} kN·m (PL = {P * L / 1e3:.3f})")
    print(f"Error {abs(a['tip'] - a['expected']) / a['expected']:.1e}")
