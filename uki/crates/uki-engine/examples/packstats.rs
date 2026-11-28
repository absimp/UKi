//! Where a pack's bytes go: packstats <pack>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = uki_format::Pack::from_bytes(&std::fs::read(&a[1]).unwrap()).unwrap();
    let n = |v: &dyn erased| v.len();
    trait erased { fn len(&self) -> usize; }
    impl<T: serde::Serialize> erased for T { fn len(&self) -> usize { postcard::to_stdvec(self).map(|v| v.len()).unwrap_or(0) } }
    println!("art {}  base {}  options {}  variants {}  worn {}  colors {}  sliders {}",
        n(&p.shapes), n(&p.base),
        p.tabs.iter().map(|t| n(&t.options)).sum::<usize>(),
        p.tabs.iter().map(|t| n(&t.variants)).sum::<usize>(),
        p.tabs.iter().map(|t| n(&t.hide) + n(&t.show)).sum::<usize>(),
        p.tabs.iter().map(|t| n(&t.bindings) + n(&t.toggles)).sum::<usize>(),
        n(&p.sliders));
    let mut v: Vec<(usize, &str)> = p.tabs.iter().map(|t| (n(&t.options) + n(&t.variants), t.name.as_str())).collect();
    v.sort_by(|a, b| b.cmp(a));
    println!("biggest tabs: {:?}", &v[..8]);
}
