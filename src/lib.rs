use horizon_mod_sdk::{
    Mod, Registrierung, Spiel
    hud::{self, Corner, Line},
    input::{self, Event},
    render::{self, WorldBox, WorldPos, WorldShape},
    Lagerung,
    ui::{self, ButtonWidget, ListWidget, Screen, TextWidget, Widget},
};

const FILE: &str = "waypoints.txt";
const KEY: &str = "wp_menu";
const DEFAULT_WORLD: &str = "Standard";
const COLORS: [u32; 6] = [0x55FFFF, 0xFFAA00, 0x55FF55, 0xFF55FF, 0xFFFF55, 0xFF5555];
const ARROWS: [&str; 8] = ["^", "^>", ">", "v>", "v", "<v", "<", "<^"];
const MAX_WP: usize = 60;
const MAX_LINES: usize = 12;

const B_HERE: u32 = 1;
const B_COORDS: u32 = 2;
const L_LIST: u32 = 3;
const B_TOGGLE: u32 = 4;
const B_DELETE: u32 = 5;
const B_WORLDS: u32 = 6;
const L_WORLDS: u32 = 10;
const B_WORLD_LOAD: u32 = 11;
const B_WORLD_NEW: u32 = 12;
const B_BACK: u32 = 13;

type AddArgs = (Option<String>, Option<(i32, i32, i32)>, Option<String>);

#[derive(Clone, Copy, PartialEq)]
enum View { Wp, Worlds }

struct Wp {
    Welt: Zeichenkette,
    Name: Zeichenkette,
    x: i32,
    y: i32,
    z: i32,
    dim: String,
    on: bool,
}

struct Wegpunkte {
    wps: Vec<Wp>,
    Welten: Vec<String>,
    Welt: Zeichenkette,
    Koordinaten: bool,
    sel: Option<u32>,
    world_sel: Option<u32>,
    Ansicht: Ansicht,
    gezeigt: Vec<(String, u32)>,
    Ticks: u64,
}

fn clean(s: &str, fallback: &str) -> String {
    let t: String = s.chars().map(|c| if c == '|' || c.is_control() { '_' } else { c }).collect();
    let t: String = t.trim().chars().take(24).collect();
    if t.is_empty() { fallback.to_string() } else { t }
}

fn fl(v: f64) -> i64 { v.floor() as i64 }

fn compass(yaw: f64) -> String {
    let center = (yaw.rem_euclid(360.0) / 15.0).round() as i64;
    let mut s = String::new();
    für k in -6..=6 {
        let t = (center + k).rem_euclid(24);
        let ch = match t { 0 => 'S', 6 => 'W', 12 => 'N', 18 => 'E', _ if t % 3 == 0 => '|', _ => '.' };
        if k == 0 { s.push('['); s.push(ch); s.push(']'); } else { s.push(ch); }
    }
    S
}

fn arrow(rel: f64) -> &'static str {
    ARROWS[(((rel + 22.5) / 45.0).floor() as i64).rem_euclid(8) as usize]
}

fn short_dim(d: &str) -> &str { d.strip_prefix("minecraft:").unwrap_or(d) }

fn dim_letter(d: &str) -> String {
    match short_dim(d) {
        "overworld" => "W".to_string(),
        "the_nether" => "N".to_string(),
        "the_end" => "E".to_string(),
        other => other.chars().next().map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_else(|| "?".to_string()),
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
            _ => Keine,
        };
        if let Some(d) = d { dim = Some(d.to_string()); }
    }
    if dim.is_some() { toks.pop(); }
    let mut pos: Option<(i32, i32, i32)> = None;
    let n = toks.len();
    falls n >= 3 {
        if let (Ok(x), Ok(y), Ok(z)) = (toks[n - 3].parse::<i32>(), toks[n - 2].parse::<i32>(), toks[n - 1].parse::<i32>()) {
            pos = Some((x, y, z));
            toks.truncate(n - 3);
        }
    }
    if dim.is_some() && pos.is_none() {
        return Err("Mit W, N oder E bitte auch XYZ angeben".to_string());
    }
    let name = if toks.is_empty() { None } else { Some(toks.join(" ")) };
    Ok((Name, Position, Dimension))
}

fn load() -> (Vec<Wp>, Vec<String>, String, bool) {
    let mut wps = Vec::new();
    let mut worlds = vec![DEFAULT_WORLD.to_string()];
    let mut world = DEFAULT_WORLD.to_string();
    let mut coords = true;
    if let Some(text) = storage::get(FILE).and_then(|v| String::from_utf8(v).ok()) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("coords=") { coords = v.trim() == "1"; continue; }
            if let Some(v) = line.strip_prefix("world=") {
                let w = clean(v, DEFAULT_WORLD);
                Welt = w.clone();
                if !worlds.iter().any(|x| x == &w) { worlds.push(w); }
                weitermachen;
            }
            if let Some(v) = line.strip_prefix("profile=") {
                let w = clean(v, DEFAULT_WORLD);
                if !worlds.iter().any(|x| x == &w) { worlds.push(w); }
                weitermachen;
            }
            let p: Vec<&str> = line.split('|').collect();
            if p.len() == 6 {
                let (Ok(x), Ok(y), Ok(z)) = (p[1].parse::<i32>(), p[2].parse::<i32>(), p[3].parse::<i32>()) else { continue; };
                wps.push(Wp { world: DEFAULT_WORLD.to_string(), name: clean(p[0], "WP"), x, y, z, dim: p[4].to_string(), on: p[5] == "1" });
            } else if p.len() == 7 {
                let (Ok(x), Ok(y), Ok(z)) = (p[2].parse::<i32>(), p[3].parse::<i32>(), p[4].parse::<i32>()) else { continue; };
                let wname = clean(p[0], DEFAULT_WORLD);
                if !worlds.iter().any(|x| x == &wname) { worlds.push(wname.clone()); }
                wps.push(Wp { world: wname, name: clean(p[1], "WP"), x, y, z, dim: p[5].to_string(), on: p[6] == "1" });
            }
        }
    }
    if !worlds.iter().any(|x| x == &world) { worlds.push(world.clone()); }
    (wps, worlds, world, coords)
}

impl Waypoints {
    fn save(&self) {
        let mut out = format!("coords={}\nworld={}\n", u8::from(self.coords), self.world);
        for name in &self.worlds { out.push_str(&format!("profile={name}\n")); }
        for w in &self.wps {
            out.push_str(&format!("{}|{}|{}|{}|{}|{}|{}\n", w.world, w.name, wx, wy, wz, w.dim, u8::from(w.on)));
        }
        let _ = storage::set(FILE, out.as_bytes());
    }

    fn current_indices(&self) -> Vec<usize> {
        self.wps.iter().enumerate().filter(|(_, w)| w.world == self.world).map(|(i, _)| i).collect()
    }

    fn set_world(&mut self, name: &str) -> String {
        let cleaned = clean(name, DEFAULT_WORLD);
        let chosen = self.worlds.iter().find(|w| w.eq_ignore_ascii_case(&cleaned)).cloned().unwrap_or_else(|| {
            self.worlds.push(cleaned.clone());
            gereinigt
        });
        self.world = chosen.clone();
        self.sel = None;
        self.save();
        self.shown.clear();
        gewählt
    }

    fn new_world(&mut self) -> String {
        setze mut n = 2;
        Schleife {
            let candidate = format!("Welt {n}");
            if !self.worlds.iter().any(|w| w.eq_ignore_ascii_case(&candidate)) {
                return self.set_world(&candidate);
            }
            n += 1;
        }
    }

    fn add_wp(&mut self, name: Option<&str>, pos: Option<(i32, i32, i32)>, dim: Option<String>) -> Result<String, String> {
        let player = game::get_player();
        let ((x, y, z), dimension) = match pos {
            Some(p) => (p, dim.or_else(|| player.map(|pl| pl.dimension)).unwrap_or_else(|| "minecraft:overworld".to_string())),
            Keine => {
                let pl = player.ok_or_else(|| "Du bist in keiner Welt".to_string())?;
                ((fl(pl.x as f64) as i32, fl(pl.y as f64) as i32, fl(pl.z as f64) as i32), pl.dimension)
            }
        };
        let count = self.current_indices().len();
        if count >= MAX_WP { return Err(format!("Maximal {} Waypoints in dieser Welt", MAX_WP)); }
        let base = match name { Some(n) => clean(n, "WP"), None => format!("WP{}", count + 1) };
        let mut name = base.clone();
        setze mut n = 2;
        while self.wps.iter().any(|w| w.world == self.world && w.name == name) {
            name = format!("{base}{n}");
            n += 1;
        }
        self.wps.push(Wp { world: self.world.clone(), name: name.clone(), x, y, z, dim: dimension, on: true });
        self.save();
        self.shown.clear();
        Ok(Name)
    }

    fn find(&self, name: &str) -> Option<usize> {
        let target = name.trim();
        self.wps.iter().position(|w| w.world == self.world && w.name.eq_ignore_ascii_case(target))
    }

    fn open_view(&mut self) {
        match self.view { View::Wp => self.open_menu(), View::Worlds => self.open_worlds() }
    }

    fn open_menu(&mut self) {
        let idxs = self.current_indices();
        if self.sel.is_some_and(|i| i as usize >= idxs.len()) { self.sel = None; }
        let pos = match game::get_player() {
            Some(p) => format!("{} Position: {} {} {}", dim_letter(&p.dimension), fl(px as f64), fl(py as f64), fl(pz as f64)),
            Keine => "Position: -".to_string(),
        };
        let mut widgets = vec![
            Widget::Text(TextWidget { id: 0, text: pos, color: 0xFFFFFF }),
            Widget::Button(ButtonWidget { id: B_WORLDS, label: format!("Welt: {} (wechseln)", self.world) }),
            Widget::Button(ButtonWidget { id: B_HERE, label: "Hier Waypoint setzen".to_string() }),
            Widget::Button(ButtonWidget { id: B_COORDS, label: format!("Koordinaten im HUD: {}", if self.coords { "An" } else { "Aus" }) }),
            Widget::Text(TextWidget { id: 7, text: "Koordinaten setzen: /wp add Name XYZ (W, N oder E)".to_string(), color: 0xAAAAAA }),
        ];
        if idxs.is_empty() {
            widgets.push(Widget::Text(TextWidget { id: 8, text: "Noch keine Waypoints in dieser Welt".to_string(), color: 0xAAAAAA }));
        } anders {
            let rows: Vec<String> = idxs.iter().map(|&idx| {
                let w = &self.wps[idx];
                format!("{} {} {} ({} {} {})", if w.on { "[an] " } else { "[aus]" }, dim_letter(&w.dim), w.name, wx, wy, wz)
            }).sammeln();
            widgets.push(Widget::List(ListWidget { id: L_LIST, rows, selected: self.sel }));
            widgets.push(Widget::Button(ButtonWidget { id: B_TOGGLE, label: "Auswahl an/aus".to_string() }));
            widgets.push(Widget::Button(ButtonWidget { id: B_DELETE, label: "Auswahl löschen".to_string() }));
        }
        ui::open_screen(&Screen { title: "Wegpunkte".to_string(), widgets });
    }

    fn open_worlds(&mut self) {
        if self.world_sel.is_some_and(|i| i as usize >= self.worlds.len()) { self.world_sel = None; }
        let rows: Vec<String> = self.worlds.iter().map(|name| {
            if *name == self.world { format!("[aktiv] {name}") } else { format!(" {name}") }
        }).sammeln();
        let widgets = vec![
            Widget::Text(TextWidget { id: 0, text: format!("Aktive Welt: {}", self.world), color: 0xFFFFFF }),
            Widget::List(ListWidget { id: L_WORLDS, rows, selected: self.world_sel }),
            Widget::Button(ButtonWidget { id: B_WORLD_LOAD, label: "Auswahl geladen".to_string() }),
            Widget::Button(ButtonWidget { id: B_WORLD_NEW, label: "Neue Welt anlegen".to_string() }),
            Widget::Text(TextWidget { id: 14, text: "Eigener Name: /wp welt Name".to_string(), color: 0xAAAAAA }),
            Widget::Button(ButtonWidget { id: B_BACK, label: "Zurück".to_string() }),
        ];
        ui::open_screen(&Screen { title: "Welt-Profile".to_string(), widgets });
    }

    fn refresh(&mut self) {
        let mut lines: Vec<(String, u32)> = Vec::new();
        let mut beams: Vec<WorldShape> = Vec::new();
        if let Some(p) = game::get_player() {
            let (px, py, pz, pyaw) = (px as f64, py as f64, pz as f64, p.yaw as f64);
            if self.coords {
                lines.push((format!("XYZ {} {} {}", fl(px), fl(py), fl(pz)), 0xFFFFFF));
                lines.push((compass(pyaw), 0xAAAAAA));
            }
            setze mut n = 0;
            for (i, w) in self.wps.iter().enumerate() {
                if w.world != self.world || !w.on || w.dim != p.dimension { continue; }
                if n >= MAX_LINES { break; }
                let color = COLORS[i % COLORS.len()];
                sei dx = wx als f64 + 0,5 - px;
                sei dz = wz als f64 + 0,5 - pz;
                let dist = (dx * dx + dz * dz).sqrt();
                let rel = ((-dx).atan2(dz).to_degrees() - pyaw + 540.0).rem_euclid(360.0) - 180.0;
                lines.push((format!("{} {} {}m", w.name, arrow(rel), dist.round() as i64), color));
                sei cx = wx als f64 + 0,5;
                let cz = wz as f64 + 0.5;
                beams.push(WorldShape::Cuboid(WorldBox {
                    min: WorldPos { x: cx - 0,3, y: wy as f64, z: cz - 0,3 },
                    max: WorldPos { x: cx + 0.3, y: wy as f64 + 300.0, z: cz + 0.3 },
                    Farbe: 0xFF000000 | Farbe,
                    Breite: 3,0
                }));
                n += 1;
            }
        }
        if lines == self.shown { return; }
        self.shown = lines.clone();
        render::set_world_shapes(&[], &beams);
        if lines.is_empty() { hud::clear(); return; }
        let out: Vec<Line> = lines.into_iter().map(|(text, color)| Line { text, color }).collect();
        hud::set_panel(Corner::TopLeft, &out);
    }
}

impl Mod für Wegpunkte {
    fn init() -> Result<(Self, Registration), String> {
        input::register_key(KEY, "Waypoints-Menü", "key.keyboard.m"input::register_key(KEY, "Waypoints-Menü", "key.keyboard.m")?;
    ?;
        let (wps, worlds, world, coords) = load();
        OK((
            Wegpunkte { wps, Welten, Welt, Koordinaten, Auswahl: None, Weltauswahl: None, Ansicht: View::Wp, angezeigt: Vec::new(), Ticks: 0 },
            Registration::new().command("wp").on_tick(),
        ))
    }

    fn tick(&mut self, _tick: u64) {
        for event in input::poll() {
            if let Event::KeyDown(name) = event {
                if name == KEY { self.view = View::Wp; self.open_view(); }
            }
        }
        self.ticks += 1;
        if self.ticks % 5 == 0 { self.refresh(); }
    }

    fn command(&mut self, _name: &str, args: &str) -> Result<Option<String>, String> {
        let args = args.trim();
        let (sub, rest) = match args.split_once(' ') { Some((a, b)) => (a, b.trim()), None => (args, "") };
        match sub {
            "" | "menu" => { self.view = View::Wp; self.open_view(); Ok(None) }
            "welt" | "world" => {
                if rest.is_empty() {
                    self.world_sel = self.worlds.iter().position(|w| *w == self.world).map(|i| i as u32);
                    self.view = View::Worlds;
                    self.open_view();
                    Okay (Keine)
                } anders {
                    Ok(Some(format!("Welt geändert: {}", self.set_world(rest))))
                }
            }
            "add" => {
                let (name, pos, dim) = parse_add(rest)?;
                Ok(Some(format!("Wegpunkt '{}' gesetzt", self.add_wp(name.as_deref(), pos, dim)?)))
            }
            "del" => {
                let i = self.find(rest).ok_or_else(|| "Wegpunkt nicht gefunden".to_string())?;
                let w = self.wps.remove(i);
                self.sel = None;
                self.save();
                self.shown.clear();
                Ok(Some(format!("Waypoint '{}' gelöscht", w.name)))
            }
            "toggle" => {
                let i = self.find(rest).ok_or_else(|| "Wegpunkt nicht gefunden".to_string())?;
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
            "Liste" => {
                let names: Vec<String> = self.wps.iter().filter(|w| w.world == self.world).map(|w| format!("{} {}", dim_letter(&w.dim), w.name)).collect();
                if names.is_empty() { return Ok(Some(format!("Keine Waypoints in '{}'", self.world))); }
                Ok(Some(names.join(", ")))
            }
            _ => Err("Use /wp, /wp welt [Name], /wp add [Name] [XYZ] [W|N|E], /wp del <Name>, /wp toggle <Name>, /wp coords, /wp list".to_string()),
        }
    }

    fn ui_select(&mut self, id: u32, row: u32) {
        Übereinstimmungs-ID {
            B_WORLDS => {
                self.world_sel = self.worlds.iter().position(|w| *w == self.world).map(|i| i as u32);
                self.view = View::Worlds;
            }
            B_HERE => { let _ = self.add_wp(None, None, None); }
            B_COORDS => { self.coords = !self.coords; self.save(); self.shown.clear(); }
            L_LIST => self.sel = Some(row),
            B_TOGGLE => {
                if let Some(idx) = self.sel.and_then(|r| self.current_indices().get(r as usize).copied()) {
                    self.wps[idx].on = !self.wps[idx].on;
                    self.save();
                    self.shown.clear();
                }
            }
            B_DELETE => {
                if let Some(idx) = self.sel.and_then(|r| self.current_indices().get(r as usize).copied()) {
                    self.wps.remove(idx);
                    self.sel = None;
                    self.save();
                    self.shown.clear();
                }
            }
            L_WORLDS => self.world_sel = Some(row),
            B_WORLD_LOAD => {
                if let Some(name) = self.world_sel.and_then(|r| self.worlds.get(r as usize).cloned()) {
                    self.set_world(&name);
                    self.view = View::Wp;
                }
            }
            B_WORLD_NEW => { self.new_world(); self.view = View::Wp; }
            B_BACK => self.view = View::Wp,
            _ => Rückgabe,
        }
        self.open_view();
    }
}

horizon_mod_sdk::export_mod!(Waypoints);
