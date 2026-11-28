//! KKL dump_tree reply -> recipe with only a base (no options), to check the resolver.
//!   kklsnap <kkl folder> <dump.json> <out recipe.json>

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let movies = uki_convert::movies::load(&a[0]);
    let reply: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let pt = reply.get("parent_t").and_then(|t| serde_json::from_value::<[f64; 6]>(t.clone()).ok());
    let mut stats = uki_convert::kkltree::Stats::default();
    let base = uki_convert::kkltree::Resolver::new(&movies).snapshot(&reply["data"], pt, &mut stats);
    std::fs::write(&a[2], serde_json::to_string(&serde_json::json!({"base": base, "tabs": []})).unwrap()).unwrap();
    println!("{} nodes, {} shapes ({} unresolved), {} named clips unresolved, {} hidden playing, {} visible playing", stats.nodes, stats.shapes, stats.shapes_unresolved, stats.clips_unresolved, stats.idle, stats.playing);
    for e in &stats.examples {
        println!("  {e}");
    }
}
