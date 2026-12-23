//! Import of Logitech Gaming Software profile XML (as stored on the G13).

use crate::keycodes::canonical_name;
use crate::keys::G13Key;
use crate::model::*;
use roxmltree::{Document, Node};
use std::collections::HashMap;

pub struct ImportResult {
    pub profiles: Vec<Profile>,
    pub warnings: Vec<String>,
}

fn local<'a>(n: &Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn children<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// LGS G-key ids for the G13. G23–G29 are the thumb buttons and stick; the
/// stick directions follow LGS's World of Warcraft defaults (G26 forward,
/// G27 right, G28 back, G29 left). The thumb-button order is a best guess.
fn g13_key(context: &str) -> Option<G13Key> {
    use G13Key::*;
    let n: u32 = context.strip_prefix('G')?.parse().ok()?;
    Some(match n {
        1..=22 => crate::keys::ALL_KEYS[(n - 1) as usize],
        23 => ThumbLeft,
        24 => ThumbDown,
        25 => StickPress,
        26 => StickUp,
        27 => StickRight,
        28 => StickDown,
        29 => StickLeft,
        _ => return None,
    })
}

fn key_name(v: &str) -> Option<String> {
    canonical_name(v).map(str::to_string)
}

fn parse_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let p = |i| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

/// Convert one LGS `<macro>` into an action. Err = reason it can't be.
fn macro_action(m: Node) -> Result<Action, String> {
    let body = m.children().find(|c| c.is_element()).ok_or("empty macro")?;
    match local(&body) {
        "keystroke" => {
            let keys: Vec<String> = children(body, "key")
                .filter_map(|k| k.attribute("value"))
                .map(|v| key_name(v).ok_or(format!("unknown key {v}")))
                .collect::<Result<_, _>>()?;
            if keys.is_empty() {
                return Err("keystroke without keys".into());
            }
            Ok(Action::Keys { keys })
        }
        "multikey" => {
            let mut steps = Vec::new();
            for e in body.children().filter(|c| c.is_element()) {
                match local(&e) {
                    "key" => {
                        let v = e.attribute("value").unwrap_or("");
                        let key = key_name(v).ok_or(format!("unknown key {v}"))?;
                        let op = if e.attribute("direction") == Some("up") {
                            StepOp::KeyUp { key }
                        } else {
                            StepOp::KeyDown { key }
                        };
                        steps.push(MacroStep { op, delay_ms: 0 });
                    }
                    "delay" => {
                        let ms = ["milliseconds", "ms", "value", "duration"]
                            .iter()
                            .find_map(|a| e.attribute(*a))
                            .and_then(|v| v.parse::<u32>().ok())
                            .unwrap_or(0);
                        if let Some(last) = steps.last_mut() {
                            last.delay_ms += ms;
                        } else {
                            steps.push(MacroStep { op: StepOp::Wait, delay_ms: ms });
                        }
                    }
                    other => return Err(format!("unsupported multikey element <{other}>")),
                }
            }
            // A plain down/up of one key is just that key.
            if let [MacroStep { op: StepOp::KeyDown { key: a }, delay_ms: 0 },
                    MacroStep { op: StepOp::KeyUp { key: b }, .. }] = steps.as_slice()
            {
                if a == b {
                    return Ok(Action::Keys { keys: vec![a.clone()] });
                }
            }
            Ok(Action::Macro { steps })
        }
        "mousefunction" => {
            let task = children(body, "do").next().and_then(|d| d.attribute("task")).unwrap_or("");
            let button = match task {
                "leftclick" => MouseButton::Left,
                "rightclick" => MouseButton::Right,
                "middleclick" => MouseButton::Middle,
                "backclick" | "back" => MouseButton::Back,
                "forwardclick" | "forward" => MouseButton::Forward,
                t => return Err(format!("unsupported mouse function \"{t}\"")),
            };
            Ok(Action::Mouse(MouseAction { button: Some(button), ..Default::default() }))
        }
        "hotkeys" => {
            let task = children(body, "do").next().and_then(|d| d.attribute("task")).unwrap_or("");
            let k = match task {
                "copy" => "C",
                "paste" => "V",
                "cut" => "X",
                "undo" => "Z",
                "redo" => "Y",
                "selectall" => "A",
                t => return Err(format!("unsupported hotkey \"{t}\"")),
            };
            Ok(Action::Keys { keys: vec!["Ctrl".into(), k.into()] })
        }
        "textblock" | "text" => {
            let text: String = body.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
            Ok(Action::Text { text, press_ms: 10, gap_ms: 10 })
        }
        other => Err(format!("\"{other}\" macros are not supported")),
    }
}

pub fn import_xml(xml: &str) -> Result<ImportResult, String> {
    let doc = Document::parse(xml).map_err(|e| format!("XML: {e}"))?;
    let mut profiles = Vec::new();
    let mut warnings = Vec::new();
    for pnode in doc.root_element().children().filter(|c| c.is_element() && local(c) == "profile") {
        let name = pnode.attribute("name").unwrap_or("Imported profile").to_string();
        let mut p = Profile::new(&name);

        for t in children(pnode, "target") {
            if let Some(path) = t.attribute("path").filter(|s| !s.is_empty()) {
                p.apps.push(AppRule { exe: path.to_string(), when: AppWhen::Focused });
            }
        }

        let mut macros: HashMap<&str, (String, Result<Action, String>)> = HashMap::new();
        for m in pnode.descendants().filter(|n| n.is_element() && local(n) == "macro") {
            if let Some(guid) = m.attribute("guid") {
                let mname = m.attribute("name").unwrap_or("?").to_string();
                macros.insert(guid, (mname, macro_action(m)));
            }
        }

        let mut skipped = Vec::new();
        for a in pnode.children().filter(|c| c.is_element() && local(c) == "assignments") {
            if !a.attribute("devicecategory").unwrap_or("").contains("LeftHandedController") {
                continue;
            }
            for asg in children(a, "assignment") {
                // backup="true" entries are the defaults the user overrode.
                if asg.attribute("backup") == Some("true") {
                    continue;
                }
                let (Some(ctx), Some(guid)) = (asg.attribute("contextid"), asg.attribute("macroguid")) else {
                    continue;
                };
                let bank = match asg.attribute("shiftstate").and_then(|s| s.parse::<usize>().ok()) {
                    Some(s @ 1..=3) => s - 1,
                    _ => continue,
                };
                let Some(key) = g13_key(ctx) else { continue };
                match macros.get(guid) {
                    Some((mname, Ok(action))) => {
                        // Keep the Logitech macro name when it says more than the action does.
                        let label = if *mname != action.summary() { mname.clone() } else { String::new() };
                        p.banks[bank].map.insert(key, Mapping { label, action: action.clone(), ..Default::default() });
                    }
                    Some((mname, Err(why))) => skipped.push(format!("{ctx} \"{mname}\" ({why})")),
                    None => skipped.push(format!("{ctx} (missing macro)")),
                }
            }
        }
        if !skipped.is_empty() {
            skipped.sort();
            skipped.dedup();
            warnings.push(format!("\"{name}\": skipped {}", skipped.join(", ")));
        }

        for b in pnode.children().filter(|c| c.is_element() && local(c) == "backlight") {
            if !b.attribute("devicemodel").unwrap_or("").contains("G13") {
                continue;
            }
            for m in children(b, "mode") {
                let bank = m.attribute("shiftstate").and_then(|s| s.parse::<usize>().ok());
                if let (Some(s @ 1..=3), Some(c)) = (bank, m.attribute("color").and_then(parse_color)) {
                    p.colors[s - 1] = c;
                }
            }
        }
        p.stick_sections = 0; // Logitech's diagonals press two directions
        p.upgrade();
        profiles.push(p);
    }
    Ok(ImportResult { profiles, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
 <profile guid="{1}" name="World of Warcraft">
  <target path="B:\WOW\WOW.EXE"/>
  <macros>
   <macro guid="{A}" name="Autorun"><multikey xmlns="x"><key direction="down" value="NUMLOCK"/><key direction="up" value="NUMLOCK"/></multikey></macro>
   <macro guid="{B}" name="Follow"><multikey xmlns="x"><key direction="down" value="SLASH"/><key direction="up" value="SLASH"/><key direction="down" value="F"/><key direction="up" value="F"/></multikey></macro>
   <macro guid="{C}" name="F4"><keystroke xmlns="y"><key value="F4"/></keystroke></macro>
   <macro guid="{D}" name="Click"><mousefunction xmlns="z"><do task="leftclick"/></mousefunction></macro>
   <macro guid="{E}" name="Bright"><function xmlns="w"><do task="cycle_brightness"/></function></macro>
  </macros>
  <assignments devicecategory="Logitech.Gaming.LeftHandedController">
   <assignment macroguid="{A}" shiftstate="1" contextid="G13"/>
   <assignment macroguid="{B}" shiftstate="2" contextid="G1"/>
   <assignment macroguid="{C}" shiftstate="1" backup="false" contextid="G4"/>
   <assignment macroguid="{A}" shiftstate="1" backup="true" contextid="G4"/>
   <assignment macroguid="{D}" shiftstate="3" contextid="G26"/>
   <assignment macroguid="{E}" shiftstate="1" contextid="G5"/>
  </assignments>
  <assignments devicecategory="Logitech.Gaming.Keyboard">
   <assignment macroguid="{C}" shiftstate="1" contextid="G9"/>
  </assignments>
  <backlight devicemodel="Logitech.Gaming.LeftHandedController.G13"><mode shiftstate="1" color="#00ffaa"/></backlight>
 </profile>
</profiles>"##;

    #[test]
    fn imports_lgs_profile() {
        let r = import_xml(SAMPLE).unwrap();
        assert_eq!(r.profiles.len(), 1);
        let p = &r.profiles[0];
        assert_eq!(p.name, "World of Warcraft");
        assert_eq!(p.apps[0].exe, r"B:\WOW\WOW.EXE");
        assert_eq!(p.colors[0], [0x00, 0xff, 0xaa]);
        assert_eq!(p.mapping(0, G13Key::G13).unwrap().action, Action::Keys { keys: vec!["Num Lock".into()] });
        assert_eq!(p.mapping(0, G13Key::G4).unwrap().action, Action::Keys { keys: vec!["F4".into()] });
        assert!(matches!(p.mapping(1, G13Key::G1).unwrap().action, Action::Macro { ref steps } if steps.len() == 4));
        assert_eq!(p.mapping(1, G13Key::G1).unwrap().label, "Follow", "macro names become labels");
        assert_eq!(p.mapping(0, G13Key::G4).unwrap().label, "", "no label when the name is just the key");
        assert!(matches!(p.mapping(2, G13Key::StickUp).unwrap().action, Action::Mouse(_)));
        assert!(p.mapping(0, G13Key::G9).is_none(), "keyboard assignments must be ignored");
        assert!(p.mapping(0, G13Key::G5).is_none());
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("G5"));
    }
}
