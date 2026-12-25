//! Character helpers.
use super::*;

impl Character {
    /// A character from text arguments: `Tab=option[:worn|:hidden]`, `Tab.setting=N`, `Slider=value`,
    /// `Tab:slot=RRGGBB`, `copy=Family/option/attach/depth/sides/Slider:v;.../RRGGBB;RRGGBB;RRGGBB[;line RRGGBB]/turn/name:N;...`,
    /// `frame=<path>@<n>`, `hide=<path>`.
    pub fn from_args(engine: &Engine, args: &[String]) -> Result<Character, String> {
    let mut ch = Character::default();
    for kv in args {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("bad argument {kv}"))?;
        if k == "hide" {
            // hide=<path>: a debugging switch (that piece not drawn)
            ch.frames.push((format!("!hide:{v}"), 0));
            continue;
        }
        if k == "frame" {
            // frame=<path>@<n>: a piece's frame (a clip KKL plays, at one moment)
            let (path, f) = v.rsplit_once('@').ok_or_else(|| format!("bad frame {kv}"))?;
            ch.frames.push((path.to_string(), f.parse().map_err(|e| format!("{kv}: {e:?}"))?));
            continue;
        }
        if k == "copy" {
            let p: Vec<&str> = v.split('/').collect();
            let num = |i: usize| p.get(i).filter(|x| !x.is_empty()).and_then(|x| x.parse::<i32>().ok());
            let mut c = AccessoryCopy { family: p[0].to_string(), option: num(1).unwrap_or(0) as u32, attach: num(2), depth: num(3), sides: num(4).unwrap_or(0) as u8, ..Default::default() };
            for kv in p.get(5).map_or("", |x| x).split(';').filter(|x| !x.is_empty()) {
                let (n, x) = kv.split_once(':').ok_or_else(|| format!("bad copy field {kv}"))?;
                c.sliders.insert(n.to_string(), x.parse().map_err(|e| format!("{kv}: {e:?}"))?);
            }
            // colours: three slots, then the line colour
            for (i, h) in p.get(6).map_or("", |x| x).split(';').enumerate().take(4) {
                if let Ok(n) = u32::from_str_radix(h, 16) {
                    let col = uki_format::Rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255);
                    if i < 3 { uki_format::set_color(&mut c.colors, i, Some(col)) } else { c.line_color = Some(col) }
                }
            }
            c.turn = p.get(7) == Some(&"turn");
            // field 8: copy settings, e.g. line:2;extra:1
            for kv in p.get(8).map_or("", |x| x).split(';').filter(|x| !x.is_empty()) {
                let (n, x) = kv.split_once(':').ok_or_else(|| format!("bad copy field {kv}"))?;
                c.settings.insert(n.to_string(), x.parse().map_err(|e| format!("{kv}: {e:?}"))?);
            }
            ch.copies.push(c);
            continue;
        }
        if let Some((tab, field)) = k.split_once('.') {
            // Tab.depth=N, Tab.reversal=N...: a setting besides the option
            ch.settings.entry(tab.to_string()).or_default().insert(field.into(), v.parse().map_err(|e| format!("{kv}: {e:?}"))?);
            continue;
        }
        if let Some((tab, slot)) = k.split_once(':') {
            let n = u32::from_str_radix(v, 16).map_err(|e| format!("{kv}: {e:?}"))?;
            let col = uki_format::Rgba((n >> 16) as u8, (n >> 8) as u8, n as u8, 255);
            let slot = slot.parse::<u8>().map_err(|e| format!("{kv}: {e:?}"))?;
            uki_format::set_color(ch.colors.entry(tab.to_string()).or_default(), slot as usize, Some(col));
        } else if engine.is_slider(k) {
            // Slider=value
            ch.sliders.insert(k.to_string(), v.parse().map_err(|e| format!("{kv}: {e:?}"))?);
        } else {
            // Tab=option, Tab=option:hidden (not worn) or Tab=option:worn
            let (v, worn) = v.split_once(':').map_or((v, None), |(o, w)| (o, Some(w == "worn")));
            ch.options.insert(k.to_string(), v.parse().map_err(|e| format!("{kv}: {e:?}"))?);
            if let Some(w) = worn {
                ch.worn.insert(k.to_string(), w);
            }
        }
    }
    Ok(ch)
    }
}
