"""A session with the engine: one open model, as in the window (0.11.12).

The session starts ``datum-mesh-cli mcp`` and sends it one JSON message a line (JSON-RPC 2.0, the
Model Context Protocol's tools), so a model stays open between commands. Every command sent can be
kept (``record``) in the form ``datum-mesh-cli run SCRIPT.json`` replays.
"""

import json
import os
import shutil
import subprocess
import sys

_EXE = "datum-mesh-cli.exe" if os.name == "nt" else "datum-mesh-cli"


class DatumMeshError(Exception):
    """A command refused, with the engine's own words."""


def find_cli():
    """The command line: ``DATUM_MESH_CLI``, then the one installed beside this package (the
    program's ``cli`` folder), then a build in this repository, then the path. None if none."""
    env = os.environ.get("DATUM_MESH_CLI")
    if env and os.path.isfile(env):
        return env
    here = os.path.dirname(os.path.abspath(__file__))
    root = os.path.dirname(os.path.dirname(here))
    for p in (os.path.join(root, "cli", _EXE), os.path.join(root, "resources", "cli", _EXE),
              os.path.join(root, "target", "release", _EXE), os.path.join(root, "target", "debug", _EXE)):
        if os.path.isfile(p):
            return p
    return shutil.which("datum-mesh-cli")


class Session:
    """One open model in the engine. Use it in a ``with`` block, or call ``close()``.

    ``cli``: the command line to run (default: ``find_cli()``). ``record``: a list that every
    command is added to as ``{"command": …, "params": {…}}``.
    """

    def __init__(self, cli=None, record=None):
        self.cli = cli or find_cli()
        if not self.cli:
            raise DatumMeshError("The Datum Mesh command line (datum-mesh-cli) was not found: set DATUM_MESH_CLI to its path. It is installed in the program's cli folder.")
        self.record = record
        self._id = 0
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        self._p = subprocess.Popen([self.cli, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                   text=True, encoding="utf-8", bufsize=1, creationflags=flags)
        info = self._rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "datum_mesh", "version": "1"}})
        self.version = info.get("serverInfo", {}).get("version")
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    # ---------------------------------------------------------------- the connection

    def _send(self, msg):
        if self._p is None or self._p.poll() is not None:
            raise DatumMeshError("The session is closed.")
        self._p.stdin.write(json.dumps(msg) + "\n")
        self._p.stdin.flush()

    def _rpc(self, method, params):
        self._id += 1
        self._send({"jsonrpc": "2.0", "id": self._id, "method": method, "params": params})
        line = self._p.stdout.readline()
        if not line:
            raise DatumMeshError("The command line ended without answering.")
        reply = json.loads(line)
        if "error" in reply:
            raise DatumMeshError(reply["error"].get("message", str(reply["error"])))
        return reply["result"]

    def call(self, command, **params):
        """Run one command with its parameters; its answer as Python values."""
        params = {k: v for k, v in params.items() if v is not None}
        if self.record is not None:
            self.record.append({"command": command, "params": params})
        r = self._rpc("tools/call", {"name": command, "arguments": params})
        text = r["content"][0]["text"] if r.get("content") else ""
        if r.get("isError"):
            raise DatumMeshError(text)
        try:
            return json.loads(text)
        except ValueError:
            return text

    def close(self):
        if self._p is not None:
            try:
                self._p.stdin.close()
                self._p.wait(timeout=10)
            except Exception:
                self._p.kill()
            self._p = None

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass

    # ---------------------------------------------------------------- commands

    def commands(self):
        """Every command: its name, what it does and its parameters (a JSON schema)."""
        return [{"name": t["name"], "what": t["description"], "params": t["inputSchema"]} for t in self._rpc("tools/list", {})["tools"]]

    def examples(self):
        return self.call("examples")

    def new(self, analysis=None, example=None):
        """A blank model of an analysis (frame, space, stress, strain, axi, heat, solid,
        solidheat) or an example by its id."""
        return self.call("new", analysis=analysis, example=example)

    def open(self, path):
        return self.call("open", path=os.path.abspath(path))

    def open_current(self):
        """The model open in the window, when the script was started from its Python panel."""
        path = os.environ.get("DATUM_MESH_MODEL")
        if not path:
            raise DatumMeshError("No model was handed over: run the script from Datum Mesh's Python panel, or open a file with open().")
        return self.call("open", path=path)

    def save(self, path=None):
        return self.call("save", path=os.path.abspath(path) if path else None)

    def model(self, summary=False):
        """The open model as a dict (SI units), or only its counts."""
        return self.call("model", summary=summary or None)

    def apply(self, *ops):
        """Apply edits (see ``datum_mesh.ops``), all or nothing; the ids each made."""
        return self.call("apply", ops=list(ops))["created"]

    def undo(self):
        return self.call("undo")

    def redo(self):
        return self.call("redo")

    def check(self, near=None):
        return self.call("check", near=near)

    def solve(self, case=None, combo=None, full=False):
        """Solve; the summary (balance, extremes, warnings), or with full=True every result."""
        return self.call("solve", case=case, combo=combo, full=full or None)

    def modes(self, count=6, buckling=False, case=None, combo=None):
        return self.call("modes", count=count, buckling=buckling or None, case=case, combo=combo)

    def export(self, path, format=None):
        return self.call("export", path=os.path.abspath(path), format=format)

    def section_table(self, shape):
        return self.call("section_table", shape=shape)

    def batch(self, paths, parallel=1, case=None, combo=None):
        """Solve .dmesh files as a job queue; each job's state, time and summary."""
        return self.call("batch", paths=[os.path.abspath(p) for p in paths], parallel=parallel, case=case, combo=combo)

    def verify(self, all=False):
        return self.call("verify", all=all or None)

    # ---------------------------------------------------------------- reading the model

    def node_at(self, x, y, z=0.0, tol=1e-9):
        """The id of the node at (x, y, z) in a frame, or None."""
        for n in self.model()["nodes"]:
            if abs(n["x"] - x) <= tol and abs(n["y"] - y) <= tol and abs(n.get("z", 0.0) - z) <= tol:
                return n["id"]
        return None

    def save_script(self, path):
        """Write the commands recorded so far as a script for ``datum-mesh-cli run``."""
        if self.record is None:
            raise DatumMeshError("Nothing was recorded: start the session with record=[].")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(self.record, f, indent=1)


if __name__ == "__main__":
    print(find_cli() or "datum-mesh-cli not found", file=sys.stderr)
