use horizon_mod_sdk::{
    Mod, Registration, game,
    hud::{self, Corner, Line},
    input::{self, Event},
    render::{self, Point, Shape, TextShape, WorldBox, WorldPos, WorldShape},
    storage,
    ui::{self, ButtonWidget, ListWidget, Screen, TextWidget, Widget},
};

const LEGACY: &str = "waypoints.txt";
const INDEX: &str = "worlds.txt";
const SETTINGS: &str = "settings.txt";
const KEY: &str = "wp_menu";
const COLORS: [u32; 6] = [0x55FFFF, 0xFFAA00, 0x55FF55, 0xFF55FF, 0xFFFF55, 0xFF5555];
const ARROWS: [&str; 8] = ["^", "^>", ">", "v>", "v", "<v", "<", "<^"];
const MAX_WP: usize = 60;
const MAX_LINES: usize = 12;
const LOOK_UP: f32 = -45.0;

const B_HERE: u32 = 1;
const B_COORDS: u32 = 2;
const L_LIST: u32 = 3;
const B_TOGGLE: u32 = 4;
const B_DELETE: u32 = 5;

type AddArgs = (Option<String>, Option<(i32, i32, i32)>, Option<String>);

struct Wp {
    name: String,
    x: i32,
    y: i32,
    z: i32,
    dim: String,
    on: bool,
}

struct Profile {
    id: u32,
    gt: u64,
    x: i32,
    y: i32,
    z: i32,
    dim: String,
}

struct Waypoints {
    wps: Vec<Wp>,
    coords: bool,
    sel: Option<u32>,
    shown: Vec<(String, u32)>,
    ticks: u64,
    profiles: Vec<Profile>,
    active: Option<u32>,
    last_gt: u64,
    compass: String,
    legacy: Option<Vec<Wp>>,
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

fn compass_text(yaw: f32) -> String {
    const NAMES: [&str; 8] = ["S", "SW", "W", "NW", "N", "NE", "E", "SE"];
    let i = ((((yaw as f64).rem_euclid(360.0)) + 22.5) / 45.0).floor() as i64;
    let at = |k: i64| NAMES[(i + k).rem_euclid(8) as usize];
    format!("{}   {}   [ {} ]   {}   {}", at(-2), at(-1), at(0), at(1), at(2))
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
        if let (Ok(x), Ok(y), Ok(z)) = (toks[n - 3].parse::<i32>(), toks[n - 2].parse::<i32>(), toks[n - 1].parse::<i32>()) {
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

fn parse_wps(text: &str) -> Vec<Wp> {
    let mut wps = Vec::new();
    for line in text.lines() {
        let p: Vec<&str> = line.split('|').collect();
        if p.len() != 6 {
            continue;
        }
        let (Ok(x), Ok(y), Ok(z)) = (p[1].parse::<i32>(), p[2].parse::<i32>(), p[3].parse::<i32>()) else {
            continue;
        };
        wps.push(Wp { name: clean(p[0]), x, y, z, dim: p[4].to_string(), on: p[5] == "1" });
        if wps.len() >= MAX_WP {
            break;
        }
    }
    wps
}

fn encode_wps(wps: &[Wp]) -> String {
    let mut out = String::new();
    for w in wps {
        out.push_str(&format!("{}|{}|{}|{}|{}|{}\n", w.name, w.x, w.y, w.z, w.dim, u8::from(w.on)));
    }
    out
}

fn wp_file(id: u32) -> String {
    format!("wp_{id}.txt")
}

fn load_wps(id: u32) -> Vec<Wp> {
    storage::get(&wp_file(id))
        .and_then(|v| String::from_utf8(v).ok())
        .map(|t| parse_wps(&t))
        .unwrap_or_default()
}

fn load_index() -> Vec<Profile> {
    let mut out = Vec::new();
    if let Some(text) = storage::get(INDEX).and_then(|v| String::from_utf8(v).ok()) {
        for line in text.lines() {
            let p: Vec<&str> = line.split('|').collect();
            if p.len() != 6 {
                continue;
            }
            let (Ok(id), Ok(gt), Ok(x), Ok(y), Ok(z)) = (
                p[0].parse::<u32>(),
                p[1].parse::<u64>(),
                p[2].parse::<i32>(),
                p[3].parse::<i32>(),
                p[4].parse::<i32>(),
            ) else {
                continue;
            };
            out.push(Profile { id, gt, x, y, z, dim: p[5].to_string() });
        }
    }
    out
}

fn load_coords(legacy_text: Option<&str>) -> bool {
    if let Some(text) = storage::get(SETTINGS).and_then(|v| String::from_utf8(v).ok()) {
        return text.trim() != "coords=0";
    }
    if let Some(t) = legacy_text {
        for line in t.lines() {
            if let Some(v) = line.strip_prefix("coords=") {
                return v.trim() == "1";
            }
        }
    }
    true
}

impl Waypoints {
    fn save_settings(&self) {
        let _ = storage::set(SETTINGS, format!("coords={}\n", u8::from(self.coords)).as_bytes());
    }

    fn save_index(&self) {
        let mut out = String::new();
        for p in &self.profiles {
            out.push_str(&format!("{}|{}|{}|{}|{}|{}\n", p.id, p.gt, p.x, p.y, p.z, p.dim));
        }
        let _ = storage::set(INDEX, out.as_bytes());
    }

    fn save(&self) {
        if let Some(id) = self.active {
            let _ = storage::set(&wp_file(id), encode_wps(&self.wps).as_bytes());
        }
    }

    fn new_profile(&mut self, x: f64, y: f64, z: f64, dim: &str, gt: u64) -> u32 {
        let id = self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let wps = self.legacy.take().unwrap_or_default();
        let _ = storage::set(&wp_file(id), encode_wps(&wps).as_bytes());
        self.profiles.push(Profile { id, gt, x: fl(x) as i32, y: fl(y) as i32, z: fl(z) as i32, dim: dim.to_string() });
        self.save_index();
        id
    }

    fn update_profile(&mut self, x: f64, y: f64, z: f64, dim: &str, gt: u64) {
        let Some(id) = self.active else {
            return;
        };
        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
            p.gt = gt;
            p.x = fl(x) as i32;
            p.y = fl(y) as i32;
            p.z = fl(z) as i32;
            p.dim = dim.to_string();
        }
        self.save_index();
    }

    fn switch_to(&mut self, id: u32) {
        self.save();
        self.active = Some(id);
        self.wps = load_wps(id);
        self.sel = None;
        self.shown.clear();
    }

    fn select_world(&mut self, x: f64, y: f64, z: f64, dim: &str, gt: u64) {
        let mut best: Option<(f64, u32)> = None;
        for pr in &self.profiles {
            if pr.dim != dim || gt + 40 < pr.gt {
                continue;
            }
            let gap = gt as i64 - pr.gt as i64;
            let dx = pr.x as f64 - x;
            let dz = pr.z as f64 - z;
            let d = (dx * dx + dz * dz).sqrt();
            let dy = (pr.y as f64 - y).abs();
            let same_clock = gap <= 100;
            if dy <= 60.0 && ((same_clock && d <= 100.0) || d <= 40.0) {
                let better = match best {
                    Some((bd, _)) => d < bd,
                    None => true,
                };
                if better {
                    best = Some((d, pr.id));
                }
            }
        }
        let id = match best {
            Some((_, id)) => id,
            None => self.new_profile(x, y, z, dim, gt),
        };
        self.switch_to(id);
        self.update_profile(x, y, z, dim, gt);
    }

    fn world_tick(&mut self) {
        let (Some(p), Some(c)) = (game::get_player(), game::get_clock()) else {
            return;
        };
        let gt = c.game_time;
        let changed = self.active.is_none() || gt < self.last_gt || gt > self.last_gt + 100;
        self.last_gt = gt;
        if changed {
            self.select_world(p.x, p.y, p.z, &p.dimension, gt);
        } else if self.ticks % 20 == 0 {
            self.update_profile(p.x, p.y, p.z, &p.dimension, gt);
        }
    }

    fn add_wp(&mut self, name: Option<&str>, pos: Option<(i32, i32, i32)>, dim: Option<String>) -> Result<String, String> {
        if self.active.is_none() {
            return Err("Du bist in keiner Welt".to_string());
        }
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
        let base = match name {
            Some(n) => clean(n),
            None => format!("WP{}", self.wps.len() + 1),
        };
        let mut name = base.clone();
        let mut n = 2;
        while self.wps.iter().any(|w| w.name == name) {
            name = format!("{base}{n}");
            n += 1;
        }
        self.wps.push(Wp { name: name.clone(), x, y, z, dim: dimension, on: true });
        self.save();
        self.shown.clear();
        Ok(name)
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.wps.iter().position(|w| w.name.eq_ignore_ascii_case(name.trim()))
    }

    fn open_menu(&mut self) {
        if self.sel.is_some_and(|i| i as usize >= self.wps.len()) {
            self.sel = None;
        }
        let pos = match game::get_player() {
            Some(p) => format!("{} Position: {} {} {}", dim_letter(&p.dimension), fl(p.x), fl(p.y), fl(p.z)),
            None => "Position: -".to_string(),
        };
        let title = match self.active {
            Some(id) => format!("Waypoints (Welt {id})"),
            None => "Waypoints".to_string(),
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
                text: "Koordinaten setzen: /wp add Name X Y Z (W, N oder E)".to_string(),
                color: 0xAAAAAA,
            }),
        ];
        if self.wps.is_empty() {
            widgets.push(Widget::Text(TextWidget { id: 6, text: "Noch keine Waypoints".to_string(), color: 0xAAAAAA }));
        } else {
            let rows: Vec<String> = self
                .wps
                .iter()
                .map(|w| {
                    format!(
                        "{} {} {}  ({} {} {})",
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
        ui::open_screen(&Screen { title, widgets });
    }

    fn update_compass(&mut self) {
        let text = match game::get_player() {
            Some(p) if p.pitch <= LOOK_UP => compass_text(p.yaw),
            _ => String::new(),
        };
        if text == self.compass {
            return;
        }
        self.compass = text.clone();
        if text.is_empty() {
            render::set_hud(&[]);
        } else {
            let (w, _) = render::gui_size();
            render::set_hud(&[Shape::Text(TextShape {
                text,
                at: Point { x: w / 2.0, y: 6.0 },
                color: 0xFFFFFF,
                centered: true,
                shadow: true,
            })]);
        }
    }

    fn refresh(&mut self) {
        let mut lines: Vec<(String, u32)> = Vec::new();
        let mut beams: Vec<WorldShape> = Vec::new();
        if let Some(p) = game::get_player() {
            if self.coords {
                lines.push((
                    format!("{} XYZ {} {} {}", dim_letter(&p.dimension), fl(p.x), fl(p.y), fl(p.z)),
                    0xFFFFFF,
                ));
                lines.push((facing(p.yaw).to_string(), 0xAAAAAA));
            }
            let mut n = 0;
            for (i, w) in self.wps.iter().enumerate() {
                if !w.on || w.dim != p.dimension {
                    continue;
                }
                if n >= MAX_LINES {
                    break;
                }
                let color = COLORS[i % COLORS.len()];
                let dx = w.x as f64 + 0.5 - p.x;
                let dz = w.z as f64 + 0.5 - p.z;
                let dist = (dx * dx + dz * dz).sqrt();
                let target = (-dx).atan2(dz).to_degrees();
                let rel = (target - p.yaw as f64 + 540.0).rem_euclid(360.0) - 180.0;
                lines.push((format!("{} {} {}m", w.name, arrow(rel), dist.round() as i64), color));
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
        let profiles = load_index();
        let legacy_text = if profiles.is_empty() && storage::get(INDEX).is_none() {
            storage::get(LEGACY).and_then(|v| String::from_utf8(v).ok())
        } else {
            None
        };
        let legacy = legacy_text.as_deref().map(parse_wps).filter(|w| !w.is_empty());
        let coords = load_coords(legacy_text.as_deref());
        Ok((
            Waypoints {
                wps: Vec::new(),
                coords,
                sel: None,
                shown: Vec::new(),
                ticks: 0,
                profiles,
                active: None,
                last_gt: 0,
                compass: String::new(),
                legacy,
            },
            Registration::new().command("wp").on_tick(),
        ))
    }

    fn tick(&mut self, _tick: u64) {
        self.ticks += 1;
        self.world_tick();
        for event in input::poll() {
            if let Event::KeyDown(name) = event {
                if name == KEY {
                    self.open_menu();
                }
            }
        }
        self.update_compass();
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
            "add" => {
                let (name, pos, dim) = parse_add(rest)?;
                let n = self.add_wp(name.as_deref(), pos, dim)?;
                Ok(Some(format!("Waypoint '{n}' gesetzt")))
            }
            "del" => {
                let i = self.find(rest).ok_or_else(|| "Waypoint nicht gefunden".to_string())?;
                let w = self.wps.remove(i);
                self.sel = None;
                self.save();
                self.shown.clear();
                Ok(Some(format!("Waypoint '{}' gelöscht", w.name)))
            }
            "toggle" => {
                let i = self.find(rest).ok_or_else(|| "Waypoint nicht gefunden".to_string())?;
                self.wps[i].on = !self.wps[i].on;
                let on = self.wps[i].on;
                self.save();
                self.shown.clear();
                Ok(Some(format!("'{}': {}", self.wps[i].name, if on { "an" } else { "aus" })))
            }
            "coords" => {
                self.coords = !self.coords;
                self.save_settings();
                self.shown.clear();
                Ok(Some(format!("Koordinaten: {}", if self.coords { "an" } else { "aus" })))
            }
            "list" => {
                if self.wps.is_empty() {
                    return Ok(Some("Keine Waypoints".to_string()));
                }
                let names: Vec<String> =
                    self.wps.iter().map(|w| format!("{} {}", dim_letter(&w.dim), w.name)).collect();
                Ok(Some(names.join(", ")))
            }
            "world" => {
                let (Some(p), Some(c)) = (game::get_player(), game::get_clock()) else {
                    return Err("Du bist in keiner Welt".to_string());
                };
                if rest.is_empty() {
                    let all: Vec<String> = self.profiles.iter().map(|p| format!("Welt {}", p.id)).collect();
                    let now = match self.active {
                        Some(id) => format!("Welt {id}"),
                        None => "-".to_string(),
                    };
                    return Ok(Some(format!("Aktiv: {now}. Alle: {}", all.join(", "))));
                }
                let id = if rest == "new" {
                    self.new_profile(p.x, p.y, p.z, &p.dimension, c.game_time)
                } else {
                    let id: u32 = rest.parse().map_err(|_| "Use /wp world, /wp world <Nummer> oder /wp world new".to_string())?;
                    if !self.profiles.iter().any(|q| q.id == id) {
                        return Err("Diese Welt gibt es nicht".to_string());
                    }
                    id
                };
                self.switch_to(id);
                self.update_profile(p.x, p.y, p.z, &p.dimension, c.game_time);
                Ok(Some(format!("Aktive Welt: {id}")))
            }
            _ => Err("Use /wp, /wp add [Name] [X Y Z] [W|N|E], /wp del <Name>, /wp toggle <Name>, /wp coords, /wp list, /wp world".to_string()),
        }
    }

    fn ui_select(&mut self, id: u32, row: u32) {
        match id {
            B_HERE => {
                let _ = self.add_wp(None, None, None);
            }
            B_COORDS => {
                self.coords = !self.coords;
                self.save_settings();
                self.shown.clear();
            }
            L_LIST => self.sel = Some(row),
            B_TOGGLE => {
                if let Some(i) = self.sel {
                    if let Some(w) = self.wps.get_mut(i as usize) {
                        w.on = !w.on;
                        self.save();
                        self.shown.clear();
                    }
                }
            }
            B_DELETE => {
                if let Some(i) = self.sel {
                    if (i as usize) < self.wps.len() {
                        self.wps.remove(i as usize);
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
