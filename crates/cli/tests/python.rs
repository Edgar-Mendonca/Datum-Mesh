//! The Python package's own tests (0.11.12, `python/tests`), run against this build of the command
//! line when a Python 3 is on the path; said and skipped when none is.

#[test]
fn the_python_package_passes_its_tests() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let py = ["python3", "python"].into_iter().find(|p| std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("Python 3")));
    let Some(py) = py else {
        eprintln!("No Python 3 on the path: the Python package's tests did not run.");
        return;
    };
    let out = std::process::Command::new(py)
        .args(["-m", "unittest", "discover", "-v", "-s"])
        .arg(root.join("python/tests"))
        .env("DATUM_MESH_CLI", env!("CARGO_BIN_EXE_datum-mesh-cli"))
        .env_remove("DATUM_MESH_WRITE_TRANSCRIPT")
        .output()
        .expect("python runs");
    let err = String::from_utf8_lossy(&out.stderr);
    eprintln!("{err}");
    assert!(out.status.success(), "the Python tests failed:\n{err}");
    assert!(!err.contains("skipped"), "a live test was skipped:\n{err}");
}
