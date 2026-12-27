//! The verification record as Markdown, from the benchmarks this version solves:
//! VERIFY_COMMIT=$(git rev-parse --short HEAD) cargo run -q -p datum-core --example verify > docs/verification/<version>.md
fn main() {
    let rows = datum_core::bench::run();
    println!("# Datum Mesh {}: verification record\n", env!("CARGO_PKG_VERSION"));
    // 0.10.14 (the standards review): the record says what it ran on.
    let commit = std::env::var("VERIFY_COMMIT").unwrap_or_else(|_| "not recorded".into());
    let build = if cfg!(debug_assertions) { "debug" } else { "release" };
    println!("Source commit `{commit}` · platform {}-{} · {build} build · Rust engine `datum-core` {}.\n", std::env::consts::OS, std::env::consts::ARCH, env!("CARGO_PKG_VERSION"));
    println!("Every row was solved by Datum Mesh's engine and compared with a known answer. The same checks run as tests (`cargo test`, `bench.rs`) and in the app (Help › Verification). SI units.\n");
    // 0.11.3: each row's tolerance (the error it must stay within) beside its error.
    println!("| # | Benchmark | Quantity | Datum Mesh | Reference | Error | Tolerance | Source | |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    for r in &rows {
        println!("| {} | {} | {} | {:.6e} | {:.6e} | {:.1e} | {:.0e} | {} | {} |", r.bench, r.name, r.quantity, r.result, r.reference, r.error, r.tolerance, r.source, if r.pass { "pass" } else { "FAIL" });
    }
    println!("\n{} of {} checks pass.", rows.iter().filter(|r| r.pass).count(), rows.len());
    println!("\n## Failed\n");
    let failed: Vec<_> = rows.iter().filter(|r| !r.pass).collect();
    if failed.is_empty() {
        println!("None: every check above passed.");
    }
    for r in failed {
        println!("- {} · {}: {} ({:.6e} against {:.6e})", r.bench, r.name, r.quantity, r.result, r.reference);
    }
    println!("\n## Not yet verified\n\nWhat these checks do not yet cover, and what was measured. Nothing here is claimed as verified.\n");
    for g in datum_core::bench::not_verified() {
        println!("- **{}.** {}", g.what, g.why);
    }
    println!("\n## Mesh convergence\n\nThe same model solved on finer meshes: the error falls as the elements get smaller.\n");
    for r in rows.iter().filter(|r| !r.steps.is_empty()) {
        println!("**{}: {}**\n\n| Elements | Error |\n| --- | --- |", r.name, r.quantity);
        for s in &r.steps {
            println!("| {} | {:.2e} |", s[0], s[1]);
        }
        println!();
    }
    let t = datum_core::bench::timings();
    println!("## Solve times\n\nOn the machine that wrote this record (times vary with the computer; the budgets are in docs/MEMORY.md). The factor is the largest sparse factorisation the solve kept in memory; its budget is 1 GB.\n");
    println!("| Model | Unknowns | Time | Budget | Factor | |\n| --- | --- | --- | --- | --- | --- |");
    for x in &t {
        let ok = x.ms <= x.budget_ms && x.factor_mb <= 1000.0;
        println!("| {} | {} | {:.0} ms | {:.0} s | {:.0} MB | {} |", x.name, x.unknowns, x.ms, x.budget_ms / 1000.0, x.factor_mb, if ok { "within" } else { "OVER" });
    }
}
