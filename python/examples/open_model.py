"""The model open in the window, solved here: its balance and its largest movement. Run it from
Datum Mesh's Python panel (the window hands its model over); the window's model is not changed."""

import datum_mesh as dm

with dm.Session() as s:
    s.open_current()
    print("Model:", s.model(summary=True))
    r = s.solve()
    print("Out of balance:", r["imbalance"])
    if "largest_movement_m" in r:
        print(f"Largest movement: {r['largest_movement_m'] * 1e3:.4f} mm")
    for w in r.get("warnings", []):
        print("Warning:", w)
