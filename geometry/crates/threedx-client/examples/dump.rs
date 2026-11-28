//! Prints what the 3Dconnexion driver reports: `cargo run -p datum-geo-3dx-client --example dump`.
//! The driver sends nothing to a program that is not in an app bundle, so only `DeviceAdded` shows here;
//! use Datum Geometry's own `.app` to see the cap move.

fn main() {
    if let Err(error) = datum_geo_3dx_client::start(
        "Datum Geometry dump",
        |event| println!("{event:?}"),
        |connected| {
            if let Err(error) = connected {
                eprintln!("{error}");
            }
        },
    ) {
        eprintln!("{error}");
        return;
    }
    std::thread::sleep(std::time::Duration::from_secs(60));
}
