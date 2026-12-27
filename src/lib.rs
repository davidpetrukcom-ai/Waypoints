use horizon_mod_sdk::{
    Mod, Registration, game,
    hud::{self, Corner, Line},
    input::{self, Event},
    render::{self, WorldBox, WorldPos, WorldShape},
    storage,
    ui::{self, ButtonWidget, ListWidget, Screen, TextWidget, Widget},
};

const FILE: &str = "waypoints_v2.txt";
const KEY: &str = "wp_menu";
const COLORS: [u32; 6] = [0x55FFFF, 0xFFAA00, 0x55FF55, 0xFF55FF, 0xFFFF55, 0xFF5555];
const ARROWS: [&str; 8] = ["^", "^>", ">", "v>", "v", "<v", "<", "<^"];
const MAX_WP: usize = 60;
const MAX_LINES: usize = 12;

const B_HERE: u32 = 1;
const B_COORDS: u32 = 2;
const L_LIST: u32 = 3;
const B_TOGGLE: u32 = 4;
const B_DELETE: u32 = 5;

type AddArgs = (Option<String>, Option<(i32, i32, i32)>, Option<String>);

struct Wp {
    world: String,
    name: String,
    x: i32,
    y: i32,
    z: i32,
    dim: String,
    on: bool,
}

struct Waypoints {
    wps: Vec<Wp>,
    world: String,
    coords: bool,
    sel: Option<u32>,
    shown: Vec<(String, u32)>,
    ticks: u64,
}

fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c == '|' || c.is_control() { '_' } else { c }).collect();
    let t: String = t.trim().chars().take(24).collect();
    if t.is_empty() { "WP".to_string() } else { t }
}

fn fl(v: f64) -> i64 {
    v.floor() as i64
}

fn facing(yaw: f32) -> &'static str {
    let y = (yaw as f64).rem_euclid(360.0);
    let i = (((y + 45.0) / 90.0).floor() as i64).rem_euclid(4);
    ["S", "W", "N", "E"][i as usize]
}

fn arrow(rel: f64) -> &'static str {
    let i = (((rel + 22.5) / 45.0).floor() as i64).rem_euclid(8);
    ARROWS[i as usize]
}

fn short_dim(d: &str) -> &str {
    d.strip_prefix("minecraft:").unwrap_or(d)
}

fn dim_letter(d: &str) -> String {
    match short_dim(d) {
        "overworld" => "W".to_string(),
        "the_nether" => "N".to_string(),
        "the_end" => "E".to_string(),
        other => other
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string()),
    }
}

fn parse_add(rest: &str) -> Result<AddArgs, String> {
    let mut toks: Vec<&str> = rest.split_whitespace().collect();
    let mut dim: Option<String> = None;
    if let Some(last) = toks.last() {
        let d = match last.to_ascii_uppercase().as_str() {
            "W" => Some("minecraft:overworld"),
            "N" => Some("minecraft:the_nether"),
            "E" => Some("minecraft:the_end"),
            _ => None,
        };
        if let Some(d) = d {
            dim = Some(d.to_string());
        }
    }
    if dim.is_some() {
        toks.pop();
    }
    let mut pos: Option<(i32, i32, i32)> = None;
    let n = toks.len();
    if n >= 3 {
        if let (Ok(x), Ok(y), Ok(z)) = (
            toks[n - 3].parse::<i32>(),
            toks[n - 2].parse::<i32>(),
            toks[n - 1].parse::<i32>(),
        ) {
            pos = Some((x, y, z));
            toks.truncate(n - 3);
        }
    }
    if dim.is_some() && pos.is_none() {
        return Err("Mit W, N oder E bitte auch X Y Z angeben".to_string());
    }
    let name = if toks.is_empty() { None } else { Some(toks.join(" ")) };
    Ok((name, pos, dim))
}

fn load() -> (Vec<Wp>, String, bool) {
    let mut wps = Vec::new();
    let mut world = "Standard".to_string();
    let mut coords = true;

    if let Some(text) = storage::get(FILE).and_then(|v| String::from_utf8(v).ok()) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("world=") {
                world = clean(v);
                continue;
            }
            if let Some(v) = line.strip_prefix("coords=") {
                coords = v.trim() == "1";
                continue;
            }
            let p: Vec<&str> = line.split('|').collect();
            if p.len() != 7 {
                continue;
            }
            let (Ok(x), Ok(y), Ok(z)) = (
                p[2].parse::<i32>(),
                p[3].parse::<i32>(),
                p[4].parse::<i32>(),
            ) else {
                continue;
            };
            wps.push(Wp {
                world: clean(p[0]),
                name: clean(p[1]),
                x,
                y,
                z,
                dim: p[5].to_string(),
                on: p[6] == "1",
            });
            if wps.len() >= MAX_WP {
                break;
            }
        }
    }
    (wps, world, coords)
}

impl Waypoints {
    fn save(&self) {
        let mut out = format!(
            "world={}\ncoords={}\n",
            self.world,
            u8::from(self.coords)
        );
        for w in &self.wps {
            out.push_str(&format!(
                "{}|{}|{}|{}|{}|{}|{}\n",
                w.world,
                w.name,
                w.x,
                w.y,
                w.z,
                w.dim,
                u8::from(w.on)
            ));
        }
        let _ = storage::set(FILE, out.as_bytes());
    }

    fn world_indices(&self) -> Vec<usize> {
        self.wps
            .iter()
            .enumerate()
            .filter(|(_, w)| w.world.eq_ignore_ascii_case(&self.world))
            .map(|(i, _)| i)
            .collect()
    }

    fn add_wp(
        &mut self,
        name: Option<&str>,
        pos: Option<(i32, i32, i32)>,
        dim: Option<String>,
    ) -> Result<String, String> {
        let player = game::get_player();
        let ((x, y, z), dimension) = match pos {
            Some(p) => {
                let d = dim
                    .or_else(|| player.map(|pl| pl.dimension))
                    .unwrap_or_else(|| "minecraft:overworld".to_string());
                (p, d)
            }
            None => {
                let Some(pl) = player else {
                    return Err("Du bist in keiner Welt".to_string());
                };
                ((fl(pl.x) as i32, fl(pl.y) as i32, fl(pl.z) as i32), pl.dimension)
            }
        };
        if self.wps.len() >= MAX_WP {
            return Err(format!("Maximal {MAX_WP} Waypoints"));
        }
        let count_in_world = self.world_indices().len();
        let base = match name {
            Some(n) => clean(n),
            None => format!("WP{}", count_in_world + 1),
        };
        let mut name = base.clone();
        let mut n = 2;
        while self
            .wps
            .iter()
            .any(|w| w.world.eq_ignore_ascii_case(&self.world) && w.name == name)
        {
            name = format!("{base}{n}");
            n += 1;
        }
        self.wps.push(Wp {
            world: self.world.clone(),
            name: name.clone(),
            x,
            y,
            z,
            dim: dimension,
            on: true,
        });
        self.save();
        self.shown.clear();
        Ok(name)
    }

    fn find_in_world(&self, name: &str) -> Option<usize> {
        self.wps.iter().position(|w| {
            w.world.eq_ignore_ascii_case(&self.world)
                && w.name.eq_ignore_ascii_case(name.trim())
        })
    }

    fn open_menu(&mut self) {
        let indices = self.world_indices();
        if self.sel.is_some_and(|i| i as usize >= indices.len()) {
            self.sel = None;
        }
        let pos = match game::get_player() {
            Some(p) => format!("Position: {} {} {} ({})", fl(p.x), fl(p.y), fl(p.z), self.world),
            None => format!("Position: - ({})", self.world),
        };
        let mut widgets = vec![
            Widget::Text(TextWidget { id: 0, text: pos, color: 0xFFFFFF }),
            Widget::Button(ButtonWidget { id: B_HERE, label: "Hier Waypoint setzen".to_string() }),
            Widget::Button(ButtonWidget {
                id: B_COORDS,
                label: format!("Koordinaten im HUD: {}", if self.coords { "An" } else { "Aus" }),
            }),
            Widget::Text(TextWidget {
                id: 7,
                text: "Welt wechseln: /wp world Name | /wp add Name X Y Z (W/N/E)".to_string(),
                color: 0xAAAAAA,
            }),
        ];
        if indices.is_empty() {
            widgets.push(Widget::Text(TextWidget {
                id: 6,
                text: "Noch keine Waypoints in dieser Welt".to_string(),
                color: 0xAAAAAA,
            }));
        } else {
            let rows: Vec<String> = indices
                .iter()
                .map(|&idx| {
                    let w = &self.wps[idx];
                    format!(
                        "{} {} {} ({} {} {})",
                        if w.on { "[an] " } else { "[aus]" },
                        dim_letter(&w.dim),
                        w.name,
                        w.x,
                        w.y,
                        w.z
                    )
                })
                .collect();
            widgets.push(Widget::List(ListWidget { id: L_LIST, rows, selected: self.sel }));
            widgets.push(Widget::Button(ButtonWidget { id: B_TOGGLE, label: "Auswahl an/aus".to_string() }));
            widgets.push(Widget::Button(ButtonWidget { id: B_DELETE, label: "Auswahl löschen".to_string() }));
        }
        ui::open_screen(&Screen { title: format!("Waypoints - {}", self.world), widgets });
    }

    fn refresh(&mut self) {
        let mut lines: Vec<(String, u32)> = Vec::new();
        let mut beams: Vec<WorldShape> = Vec::new();
        if let Some(p) = game::get_player() {
            if self.coords {
                lines.push((format!("XYZ {} {} {}", fl(p.x), fl(p.y), fl(p.z)), 0xFFFFFF));
                lines.push((facing(p.yaw).to_string(), 0xAAAAAA));
            }
            let mut n = 0;
            for (i, w) in self.wps.iter().enumerate() {
                if !w.on || !w.world.eq_ignore_ascii_case(&self.world) || w.dim != p.dimension {
                    continue;
                }
                if n >= MAX_LINES {
                    break;
                }
                let letter = dim_letter(&w.dim);
                let color = COLORS[i % COLORS.len()];
                let dx = w.x as f64 + 0.5 - p.x;
                let dz = w.z as f64 + 0.5 - p.z;
                let dist = (dx * dx + dz * dz).sqrt();
                let target = (-dx).atan2(dz).to_degrees();
                let rel = (target - p.yaw as f64 + 540.0).rem_euclid(360.0) - 180.0;
                lines.push((
                    format!("{} {} {} {}m", letter, w.name, arrow(rel), dist.round() as i64),
                    color,
                ));
                let cx = w.x as f64 + 0.5;
                let cz = w.z as f64 + 0.5;
                beams.push(WorldShape::Cuboid(WorldBox {
                    min: WorldPos { x: cx - 0.3, y: w.y as f64, z: cz - 0.3 },
                    max: WorldPos { x: cx + 0.3, y: w.y as f64 + 300.0, z: cz + 0.3 },
                    color: 0xFF000000 | color,
                    width: 3.0,
                }));
                n += 1;
            }
        }
        if lines == self.shown {
            return;
        }
        self.shown = lines.clone();
        render::set_world_shapes(&[], &beams);
        if lines.is_empty() {
            hud::clear();
            return;
        }
        let out: Vec<Line> = lines.into_iter().map(|(text, color)| Line { text, color }).collect();
        hud::set_panel(Corner::TopLeft, &out);
    }
}

impl Mod for Waypoints {
    fn init() -> Result<(Self, Registration), String> {
        input::register_key(KEY, "Waypoints-Menü", "key.keyboard.m")?;
        let (wps, world, coords) = load();
        Ok((
            Waypoints { wps, world, coords, sel: None, shown: Vec::new(), ticks: 0 },
            Registration::new().command("wp").on_tick(),
        ))
    }

    fn tick(&mut self, _tick: u64) {
        for event in input::poll() {
            if let Event::KeyDown(name) = event {
                if name == KEY {
                    self.open_menu();
                }
            }
        }
        self.ticks += 1;
        if self.ticks % 5 == 0 {
            self.refresh();
        }
    }

    fn command(&mut self, _name: &str, args: &str) -> Result<Option<String>, String> {
        let args = args.trim();
        let (sub, rest) = match args.split_once(' ') {
            Some((a, b)) => (a, b.trim()),
            None => (args, ""),
        };
        match sub {
            "" | "menu" => {
                self.open_menu();
                Ok(None)
            }
            "world" => {
                if rest.is_empty() {
                    return Ok(Some(format!("Aktuelle Welt: {}", self.world)));
                }
                self.world = clean(rest);
                self.sel = None;
                self.save();
                self.shown.clear();
                Ok(Some(format!("Welt gewechselt zu '{}'", self.world)))
            }
            "add" => {
                let (name, pos, dim) = parse_add(rest)?;
                let n = self.add_wp(name.as_deref(), pos, dim)?;
                Ok(Some(format!("Waypoint '{n}' in '{}' gesetzt", self.world)))
            }
            "del" => {
                let i = self.find_in_world(rest).ok_or_else(|| "Waypoint nicht gefunden".to_string())?;
                let w = self.wps.remove(i);
                self.sel = None;
                self.save();
                self.shown.clear();
                Ok(Some(format!("Waypoint '{}' gelöscht", w.name)))
            }
            "toggle" => {
                let i = self.find_in_world(rest).ok_or_else(|| "Waypoint nicht gefunden".to_string())?;
                self.wps[i].on = !self.wps[i].on;
                let on = self.wps[i].on;
                self.save();
                self.shown.clear();
                Ok(Some(format!("'{}': {}", self.wps[i].name, if on { "an" } else { "aus" })))
            }
            "coords" => {
                self.coords = !self.coords;
                self.save();
                self.shown.clear();
                Ok(Some(format!("Koordinaten: {}", if self.coords { "an" } else { "aus" })))
            }
            "list" => {
                let indices = self.world_indices();
                if indices.is_empty() {
                    return Ok(Some(format!("Keine Waypoints in '{}'", self.world)));
                }
                let names: Vec<String> = indices
                    .iter()
                    .map(|&idx| {
                        let w = &self.wps[idx];
                        format!("{} {}", dim_letter(&w.dim), w.name)
                    })
                    .collect();
                Ok(Some(names.join(", ")))
            }
            _ => Err("Use /wp, /wp world <Name>, /wp add [Name] [X Y Z] [W|N|E], /wp del <Name>, /wp toggle <Name>, /wp coords, /wp list".to_string()),
        }
    }

    fn ui_select(&mut self, id: u32, row: u32) {
        let indices = self.world_indices();
        match id {
            B_HERE => {
                let _ = self.add_wp(None, None, None);
            }
            B_COORDS => {
                self.coords = !self.coords;
                self.save();
                self.shown.clear();
            }
            L_LIST => self.sel = Some(row),
            B_TOGGLE => {
                if let Some(i) = self.sel {
                    if let Some(&idx) = indices.get(i as usize) {
                        self.wps[idx].on = !self.wps[idx].on;
                        self.save();
                        self.shown.clear();
                    }
                }
            }
            B_DELETE => {
                if let Some(i) = self.sel {
                    if let Some(&idx) = indices.get(i as usize) {
                        self.wps.remove(idx);
                        self.sel = None;
                        self.save();
                        self.shown.clear();
                    }
                }
            }
            _ => return,
        }
        self.open_menu();
    }
}

horizon_mod_sdk::export_mod!(Waypoints);
