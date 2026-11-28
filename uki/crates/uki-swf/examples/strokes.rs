//! Line styles of every shape in a SWF: strokes <swf> [min stroke count]
//! Prints shape id, bounds (px) and each stroke style: width px, join (0 round, 1 bevel, 2 miter), miter limit,
//! no_scale, cap, edge count.
use uki_swf::Character;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let movie = uki_swf::Movie::load_file(std::path::Path::new(&a[1])).unwrap();
    let mut ids: Vec<_> = movie.characters.keys().copied().collect();
    ids.sort();
    for id in ids {
        let Some(Character::Shape(sh)) = movie.characters.get(&id) else { continue };
        let b = &sh.bounds;
        let mut styles = Vec::new();
        for l in &sh.layers {
            for s in &l.strokes {
                let st = &s.style;
                styles.push(format!("w{} j{} m{} ns{} c{}", st.width as f32 / 20.0, st.join, st.miter, st.no_scale, st.cap));
            }
        }
        if styles.is_empty() {
            continue;
        }
        styles.sort();
        styles.dedup();
        println!("{id} [{} {} {} {}] {:?}", b.x_min as f32 / 20.0, b.y_min as f32 / 20.0, b.x_max as f32 / 20.0, b.y_max as f32 / 20.0, styles);
    }
}
