# 0.10.15 review: Datum Mesh under its own name

| # | Screenshot | What it shows |
|---|---|---|
| 1 | [1-modelled-and-meshed-with-the-renamed-engine.png](1-modelled-and-meshed-with-the-renamed-engine.png) | The real program after the rename: a 100 × 80 rectangle sketched, extruded 20 mm and meshed (6,417 tetrahedra, the same as in 0.10.14) |

Nothing in the window changes: the window never showed the old name. What changed is in the repository and the files the program writes.

## Done
- The geometry engine is kept as `geometry/` (was `app/`): its crates are `datum-geo-*`, its kernel is kept in the repository (`geometry/crates/brep`, `brep-record`) instead of being fetched, and its files, messages, folders and settings carry Datum names.
- STEP files exported from Datum Mesh name Datum Mesh as the program that wrote them (test `a_step_file_exported_names_datum_mesh`).
- A `.dmesh` saved by 0.10.14 or earlier opens, and is saved back with the new tag (tests `a_design_saved_before_the_rename_opens_and_is_saved_with_the_new_tag`, `designs_and_drawings_saved_before_the_engine_was_renamed_still_open`).
- The upstream logo, brand kit, packaging scripts and project documents were removed.
- The credit stays only where the MIT and Apache licences require it: `NOTICE`, `geometry/NOTICE`, `geometry/LICENSE-MIT`, `geometry/LICENSE-APACHE`, `geometry/ATTRIBUTION.md`, `geometry/THIRD-PARTY-LICENSES.txt`, `geometry/crates/brep/NOTICE-UPSTREAM`. A test (`hardening::the_engine_is_ours_by_name`) fails if the old names appear anywhere else.

## Said plainly
- The engine is adapted from open-source code, so our public text says that; it does not say we wrote it.
- Two speed checks in the engine's design crate fail, the same way as before the rename; they are not in our checks. The engine's own command tests cannot run in this repository (they need files from the upstream project's test folder); the bridge tests cover what Datum Mesh uses.
