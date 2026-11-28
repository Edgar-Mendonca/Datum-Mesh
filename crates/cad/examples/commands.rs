//! Lists the geometry engine's commands with their parameter schemas (for development).
fn main() {
    let mut s = datum_geo_engine::Session::new(datum_geo_doc::Document::default());
    let v = s.execute("engine.commands", &serde_json::json!({})).expect("commands");
    println!("{}", serde_json::to_string_pretty(&v).expect("json"));
}
