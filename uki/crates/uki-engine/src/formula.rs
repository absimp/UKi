//! What a rule formula (`uki_format::expr`) can read of a character and its part tree.
use super::*;
use uki_format::expr::Scope;

pub(crate) struct RuleScope<'a> {
    pub engine: &'a Engine,
    pub ch: &'a Character,
    pub tree: &'a RigNode,
    /// values earlier rules set
    pub vars: &'a HashMap<&'a str, f64>,
    /// the rule whose tables `table[i]` reads (none for a colour binding's slot formula)
    pub rule: Option<&'a uki_format::OptionSet>,
    /// `table2` for a formula without a rule (a copy holder's)
    pub table2: Option<&'a [Vec<f32>]>,
}

impl Scope for RuleScope<'_> {
    fn call(&self, name: &str, args: &[&str]) -> Option<f64> {
        let pack = &self.engine.pack;
        let tab = |n: &str| self.engine.tab_named(n);
        let piece = |p: &str| self.tree.find(p);
        Some(match (name, args) {
            ("var", [n]) => self.vars.get(n).copied().unwrap_or(0.0),
            // the tab's option (its default when the character does not choose)
            ("opt", [t]) => self.engine.rule_option(self.ch, t)? as f64,
            ("worn", [t]) => {
                tab(t)?;
                self.engine.cond_leaf(&uki_format::OrderCond { worn: Some(t.to_string()), ..Default::default() }, self.ch) as u8 as f64
            }
            // 1 while something worn (or that tab's / family's item) has the tag
            ("tag", [x]) => self.engine.has_tag(self.ch, x, None) as u8 as f64,
            ("tag", [t, x]) => self.engine.has_tag(self.ch, x, Some(t)) as u8 as f64,
            // unset: the setting's declared default (KKL's own), else 0, as conditions read it
            ("set", [t, f]) => self.ch.settings.get(*t).and_then(|m| m.get(*f)).copied().unwrap_or_else(|| {
                self.engine.tab_named(t).and_then(|x| x.settings.iter().find(|s| s.field == *f)).map_or(0, |s| s.default)
            }) as f64,
            ("slider", [s]) => self.ch.sliders.get(*s).copied().or_else(|| self.engine.slider_default(s))? as f64,
            // the slider as a share of its range (0..1)
            ("meter", [s]) => {
                let (default, range) = self.engine.slider_named(s).map(|x| (x.default, x.range)).or_else(|| self.engine.input_named(s).map(|x| (x.default, x.range)))?;
                self.ch.sliders.get(*s).copied().unwrap_or(default) as f64 / range.max(1) as f64
            }
            ("exists", [p]) => piece(p).is_some() as u8 as f64,
            // the piece's place among its siblings (0 = drawn first)
            ("index", [p]) => {
                let (parent, id) = p.rsplit_once('/')?;
                piece(parent)?.children.iter().position(|c| c.id == id)? as f64
            }
            ("shown", [p]) => path_visible(self.tree, p) as u8 as f64,
            ("frame", [p]) => piece(p)?.props.frame as f64,
            // how many frames the piece's timeline has (Flash totalFrames)
            ("frames", [p]) => pack.sprites.get(piece(p)?.sprite? as usize)?.frames.len() as f64,
            // positions are whole twips in Flash: a stored f32 within its noise of one reads as that twip exactly
            ("x", [p]) => twip_snap(piece(p)?.props.transform.0[4]),
            ("y", [p]) => twip_snap(piece(p)?.props.transform.0[5]),
            // sizes without the mirror, as the rules set them
            ("sx", [p]) => {
                let t = piece(p)?.props.transform.0;
                t[0].hypot(t[1]) as f64
            }
            ("sy", [p]) => {
                let t = piece(p)?.props.transform.0;
                t[2].hypot(t[3]) as f64
            }
            ("rot", [p]) => {
                let t = piece(p)?.props.transform.0;
                t[1].atan2(t[0]).to_degrees() as f64
            }
            // the pack's base character (what the recordings started from): its slider defaults as a share of the
            // range, its tab options, a piece's place (x, y, sx, sy, rot)
            ("meter0", [s]) => {
                let d = self.engine.slider_named(s)?;
                d.default as f64 / d.range.max(1) as f64
            }
            ("opt0", [t]) => tab(t)?.default as f64,
            ("base", [p, f]) => {
                let t = pack.base.find(p)?.props.transform.0;
                match *f {
                    "x" => t[4] as f64,
                    "y" => t[5] as f64,
                    "sx" => t[0].hypot(t[1]) as f64,
                    "sy" => t[2].hypot(t[3]) as f64,
                    "rot" => t[1].atan2(t[0]).to_degrees() as f64,
                    _ => return None,
                }
            }
            // 1 when the character sets that setting itself (not left to its default), else 0
            ("has", [t, f]) => self.ch.settings.get(*t).is_some_and(|m| m.contains_key(*f)) as u8 as f64,
            // the piece as its holder's timeline places it on that frame (1 = first; what the recording or earlier
            // rules did to it left out): x and y in whole twips, sx / sy its sizes, rot in degrees
            ("timeline", [p, f, frame]) => {
                let (parent, id) = p.rsplit_once('/')?;
                let h = piece(parent)?;
                let frame = frame.parse::<f64>().ok()?.max(1.0) as usize;
                let slot = pack.sprites.get(h.sprite? as usize)?.frames.get(frame - 1)?.iter().find(|s| s.id == id)?;
                let t = slot.transform.0;
                match *f {
                    "x" => (t[4] as f64 * 20.0).round() / 20.0,
                    "y" => (t[5] as f64 * 20.0).round() / 20.0,
                    "sx" => t[0].hypot(t[1]) as f64,
                    "sy" => t[2].hypot(t[3]) as f64,
                    "rot" => t[1].atan2(t[0]).to_degrees() as f64,
                    _ => return None,
                }
            }
            // one edge (0 left, 1 top, 2 right, 3 bottom) of the piece's named hit box, in the character's space
            ("hitbox", [p, name, edge]) => {
                let e = edge.parse::<f64>().ok()? as usize;
                self.engine.hit_boxes(self.tree, p).into_iter().find(|(n, _)| n == name)?.1.get(e).copied()? as f64
            }
            // one edge of what the piece draws (shown pieces only), in the character's space
            ("bounds", [p, edge]) => {
                let e = edge.parse::<f64>().ok()? as usize;
                let n = piece(p)?;
                let parent = p.rsplit_once('/').map_or("", |x| x.0);
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                self.engine.bounds(n, &world_of(self.tree, parent), &mut b);
                (b[0] <= b[2]).then_some(())?;
                *b.get(e)? as f64
            }
            // Flash's hitTestObject between two pieces' named hit boxes on the screen: each box placed by scale s and
            // offset (tx, ty), grown to the grid (px 0) or snapped to whole pixels (px 1; see below), then a strict
            // overlap. The answer is the highest i + 1 of a box `<a_prefix><i>` of piece a that overlaps any box
            // `<b_prefix><j>` (j <= b_max) of piece b; 0 when none does or a piece is missing.
            ("touch", [a, pa, b, pb, bmax, s, tx, ty, lo, hi, px]) => {
                let num = |v: &str| v.parse::<f64>().ok();
                let (bmax, s, tx, ty, lo, hi, px) = (num(bmax)?, num(s)?, num(tx)?, num(ty)?, num(lo)?, num(hi)?, num(px)? != 0.0);
                let grid = |b: [f32; 4]| -> [f64; 4] {
                    // Flash keeps stage coordinates in whole twips (1/20 px): round to them before the grid
                    let tw = |v: f64| (v * 20.0).round() / 20.0;
                    // px = 1: whole-pixel rects (fitted on 10,530 of KKL's logged box pairs): low edges floor(v + lo),
                    // high edges ceil(v - hi). px = 0: edges grown to the grid n + lo (low) / n + hi (high), mirrored at 0
                    let up = |v: f64, o: f64| (v - o - 1e-9).ceil() + o;
                    let down = |v: f64, o: f64| (v - o + 1e-9).floor() + o;
                    let l = |v: f64| { let v = tw(v); if px { (v + lo + 1e-9).floor() } else if v < 0.0 { -up(-v, hi) } else { down(v, lo) } };
                    let h = |v: f64| { let v = tw(v); if px { (v - hi - 1e-9).ceil() } else if v < 0.0 { -down(-v, lo) } else { up(v, hi) } };
                    [l(s * b[0] as f64 + tx), l(s * b[1] as f64 + ty), h(s * b[2] as f64 + tx), h(s * b[3] as f64 + ty)]
                };
                let other: Vec<[f64; 4]> = self
                    .engine
                    .hit_boxes(self.tree, b)
                    .into_iter()
                    .filter(|(n, _)| n.strip_prefix(*pb).and_then(|i| i.parse::<u32>().ok()).is_some_and(|i| i as f64 <= bmax))
                    .map(|(_, x)| grid(x))
                    .collect();
                let dump = crate::env("UKI_HITDUMP").is_some();
                if dump {
                    eprintln!("HITTY {s} {tx} {ty}");
                    for (n, x) in self.engine.hit_boxes(self.tree, a).into_iter().chain(self.engine.hit_boxes(self.tree, b)) {
                        let r = |v: f32, o: f64| s * v as f64 + o;
                        eprintln!("HITB {n} raw [{:.2}, {:.2}, {:.2}, {:.2}]", r(x[0], tx), r(x[1], ty), r(x[2], tx), r(x[3], ty));
                    }
                }
                let mut best = 0u32;
                for (n, x) in self.engine.hit_boxes(self.tree, a) {
                    let Some(i) = n.strip_prefix(*pa).and_then(|i| i.parse::<u32>().ok()) else { continue };
                    let x = grid(x);
                    let hit = other.iter().any(|t| t[0] < x[2] && x[0] < t[2] && t[1] < x[3] && x[1] < t[3]);
                    if dump {
                        eprintln!("HIT {a} {n} {x:?} {}", if hit { "touches" } else { "-" });
                    }
                    if hit {
                        best = best.max(i + 1);
                    }
                }
                best as f64
            }
            _ => return None,
        })
    }

    fn table(&self, name: &str, index: &[usize]) -> Option<f64> {
        match (name, index) {
            // the decimal the table was written with (-45.55, not the f32's -45.5499992), as the game's numbers are
            ("table", [i]) => self.rule?.table.get(*i).map(|v| dec(*v)),
            ("table2", [i, j]) => self.rule.map(|r| r.table2.as_slice()).or(self.table2)?.get(*i)?.get(*j).map(|v| dec(*v)),
            _ => None,
        }
    }
}

/// An f32 table value as the shortest decimal that names it.
fn dec(v: f32) -> f64 {
    format!("{v}").parse::<f64>().unwrap_or(v as f64)
}

/// An f32 position as a double: the whole twip it stands for when it is within a thousandth of a twip of one.
fn twip_snap(v: f32) -> f64 {
    let t = v as f64 * 20.0;
    if (t - t.round()).abs() < 1e-3 { t.round() / 20.0 } else { v as f64 }
}
