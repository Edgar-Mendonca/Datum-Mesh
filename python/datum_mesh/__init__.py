"""Datum Mesh from Python (0.11.12): build models, run analyses and read results.

A small package in pure Python (the standard library only). It drives the engine through the
command line installed with Datum Mesh (``datum-mesh-cli``), the same commands and the same edits
as the window, answering in JSON. No Python is linked into the program: a session starts the
command line as a separate process and talks to it over its standard input and output.

    import datum_mesh as dm
    from datum_mesh import ops

    with dm.Session() as s:
        s.new(analysis="frame")
        s.apply(ops.member([0, 0], [4, 0]))
        s.apply(ops.support(s.node_at(0, 0), "fixed"), ops.force(s.node_at(4, 0), fy=-1000))
        print(s.solve()["largest_movement_m"])

Units are SI everywhere (m, N, Pa, K, W). ``Session.commands()`` lists every command with its
parameters; ``Session.call(name, **params)`` runs any of them.
"""

from .session import DatumMeshError, Session, find_cli
from . import ops

__all__ = ["Session", "DatumMeshError", "find_cli", "ops"]
