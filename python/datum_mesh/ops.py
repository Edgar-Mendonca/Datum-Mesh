"""The window's edits as Python dicts, for ``Session.apply`` (0.11.12).

Each function returns one edit in the JSON the engine reads (``datum_core::doc::Op``). Ids are
the model's own (``Session.model()``, or what ``apply`` returns). SI units: m, N, N·m, Pa.
"""


def member(a, b, kind="beam", section=None, material=None, z=(0.0, 0.0)):
    """A member from point a to point b (x, y); a node already there is used. kind: beam or truss."""
    return {"AddMember": {"from": [float(a[0]), float(a[1])], "to": [float(b[0]), float(b[1])], "kind": kind,
                          "section": section, "material": material, "z": [float(z[0]), float(z[1])]}}


def add(item, /, **fields):
    """Add any item ({"Support": …}, {"Load": …}, {"Material": …}, …); the model gives its id."""
    fields.setdefault("id", 0)
    return {"Add": {"item": {item: fields}}}


def set_item(kind, fields):
    """Replace the item of this kind with the same id (every field given)."""
    return {"Set": {"item": {kind: fields}}}


def node(x, y, z=0.0):
    return add("Node", x=float(x), y=float(y), z=float(z))


def support(node_id, kind="fixed", **values):
    """A support at a node: fixed, pinned, rollerx, rollery, roller, or spring (kx, ky, kr …)."""
    return add("Support", at={"on": "node", "id": node_id}, kind=dict(kind=kind, **values))


def force(node_id, fx=0.0, fy=0.0, fz=0.0, case=0):
    """A force (N) at a node, in load case `case` (0: the model's first)."""
    return add("Load", case=case, at={"on": "node", "id": node_id}, kind={"kind": "force", "fx": float(fx), "fy": float(fy), "fz": float(fz)})


def moment(node_id, m=0.0, mx=0.0, my=0.0, case=0):
    """A moment (N·m) at a node: about z (counter-clockwise positive), and about x and y in 3D."""
    return add("Load", case=case, at={"on": "node", "id": node_id}, kind={"kind": "moment", "m": float(m), "mx": float(mx), "my": float(my)})


def material(m):
    """Change a material whole (a dict from ``Session.model()["materials"]``, edited)."""
    return set_item("Material", m)


def delete(*ids):
    return {"Delete": {"ids": list(ids)}}


def move(ids, dx, dy, dz=0.0):
    return {"Move": {"ids": list(ids), "dx": float(dx), "dy": float(dy), "dz": float(dz)}}
