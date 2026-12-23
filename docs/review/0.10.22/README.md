# 0.10.22 review: audit and proof

The user's plan (2026-12-22): an audit, verification and fixes before the new modules of 0.11.x. This release changes the solvers more than the window, so most of its evidence is in tests and in the verification records:

- [`../../verification/calculix.md`](../../verification/calculix.md): Datum Mesh and CalculiX 2.21 side by side on the same meshes.
- [`../../verification/0.10.22.md`](../../verification/0.10.22.md): the verification record, written from the release build.

| # | Picture | What it shows |
|---|---|---|
| 1 | [1-rafter-in-the-side-plane-upright-1536.png](1-rafter-in-the-side-plane-upright-1536.png) | Real program, 1536 × 864. A 3D frame drawn in the side (y–z) plane: two columns and a rafter rising 1.5 m over 5 m, all I 300 × 150. The rafter's web now stands upright, as the columns' do. Before, the rule y = ẑ × x laid it flat, so under gravity it bent about its weak axis (about 14 times the deflection) |

## How the audit was done

Three reviewers read the solvers against the methods they come from, each on one part:
- continuum elements and materials;
- nonlinear, dynamic and eigen solvers;
- frames, plates and load cases.

Every finding was checked against the code. Each bug fixed has a test that fails on the old code (three were run against the old code to see them fail). Two fixes were tried and taken out again; they are listed below.

## Fixed

| Where | What was wrong | How it is checked |
|---|---|---|
| 3D frames | A member sloping in the y–z plane, or diagonal in plan, had its web lying flat | `space::tests::a_members_web_stands_upright_whichever_way_it_runs`; the window draws by the same rule |
| Envelope | Every case was solved linearly (tension-only braces pushed, P-Δ left out) | `the_envelope_solves_each_case_as_the_solve_does` |
| Tension-only members | A slack member warmed was put back as soon as its ends parted | `a_warmed_slack_brace_stays_out_until_its_ends_pull_past_its_free_length` |
| Plastic plane parts with temperature | Plane strain gave 1.3 times the thermal stress (−234 MPa against −180); the thermal strain was all there from the first increment, so a free part could "collapse at 0 %" | `the_elastic_plastic_solver_takes_warming_as_the_linear_one_does` (fails on the old code) |
| Large-deformation turned parts | A total edge force was 2πr̄ times off; benchmark 43 had been given a force divided by 2πr̄ to match | `a_total_edge_force_on_a_turned_solid_is_that_force`; benchmark 43 now gives the whole force |
| Arc length | Could end past the whole load and call it reached (1.66 times, with 5 arcs) | `arc_length_follows_the_two_bar_truss_through_snap_through` (fails on the old code) |
| Buckling | A squeezed part among many pulled hard was lost: "no buckling" | `one_squeezed_member_among_many_pulled_hard_still_buckles` (fails on the old code) |
| Explicit crush | Its balance check never ran but showed "balanced, 0 %" | The legend, tree, results page, report and status bar say "not checked" and why; window check |
| 3D frames with plates | Rigid ends dropped silently on a member a plate runs along | A warning now says so |

## Newly verified
- Tension-only braces in a 3D frame, drawn in the side plane, pushed both ways. The result is H√2 and 0, exact (benchmark 24).
- A plate strip joined to a beam, bent through the beam. It matches ML/EI and ML²/2EI to 1e-4 (benchmark 22).
- The same meshes in CalculiX. They agree to within 1e-7 to 1.5e-4, and the frequencies to within 5e-6. Plane stress differs by 0.7 %; that comes from CalculiX solving plane parts as 3D slices.

## Not fixed in this version
- **Friction that should hold after the faces first slid without friction comes out at μN.** I tried a stick test for sliding nodes. It held the small nudge, with the same friction for μ = 0.3 and 0.9, but it broke the 1 mm drag, so it was taken out. A proper friction solver is needed.
- **The 3D tube crush still halves its first increment six times, then stops at 46 % of the crush.** I tried a predictor for the first try (Bathe §6.3.2). The first increment settled sooner, but the run then crept along in tiny steps (161 increments to reach 4 %), so it was taken out.
- **Every beam is Euler–Bernoulli.** Deep beams come out too stiff.
- **10-node tetrahedra converge at an order of about 2.2 to 2.5** in the largest error on the thick cylinder, under the textbook 3. 4-node tetrahedra converge at about 1.7.
- **No speed work.**

Each item is in Help › Verification under "Not yet verified".
