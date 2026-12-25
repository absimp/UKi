//! effectnodes <pack> <path> <args...>: a node with everything under it, for a character given as text arguments
//! (`Character::from_args`), once with the game's effect switches and once with them turned into effects.
use uki_engine::{Character, Engine};
use uki_format::RigNode;
fn list(n: &RigNode, p: &str, out: &mut Vec<String>) {
    out.push(format!("{p} frame {} visible {} {:?} at {:?} tint {:?} mask {:?}", n.props.frame, n.props.visible, n.kind, n.props.transform.0, n.props.tint, n.props.mask));
    n.children.iter().for_each(|c| list(c, &format!("{p}/{}", c.id), out));
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let e = Engine::new(uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap());
    let old = Character::from_args(&e, &a[3..].to_vec()).unwrap();
    let mut new = old.clone();
    e.effects_from_switches(&mut new);
    let get = |c: &Character| { let mut v = vec![]; if let Some(n) = e.build(c).find(&a[2]) { list(n, &a[2], &mut v) } v };
    let (x, y) = (get(&old), get(&new));
    if x == y { println!("same"); x.iter().for_each(|l| println!("  {l}")); return; }
    x.iter().filter(|l| !y.contains(l)).for_each(|l| println!("- {l}"));
    y.iter().filter(|l| !x.contains(l)).for_each(|l| println!("+ {l}"));
}
