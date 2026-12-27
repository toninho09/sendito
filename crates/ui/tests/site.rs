//! Records the frames of the landing page (`site/`), run on demand:
//! `make site-frames`. Every frame is the app's own screen after real requests
//! to the demo servers of `sendito-testkit`.
//!
//! A scene has one text for all the themes. Each cell points to a style, and
//! each theme gives the colors of the styles, so the page changes the theme of
//! a frame without a new download.

mod common;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{Harness, Must, open, write};
use ratatui::style::Color;
use sendito_testkit::{grpc_echo, mqtt_broker::MqttBroker, shop, tls, ws_echo};
use sendito_ui::app::Hit;
use sendito_ui::theme::{BUILTIN, Registry, TOKENS, Theme};
use serde_json::{Value, json};

type Size = (&'static str, u16, u16);

/// A terminal that fits on a phone.
const NARROW: Size = ("narrow", 46, 30);
/// The sizes of the protocol scenes, which fill the page.
const HERO: [Size; 2] = [("wide", 120, 34), NARROW];
/// The sizes of the feature scenes, which stand next to a text.
const FEATURE: [Size; 2] = [("wide", 92, 28), NARROW];

/// The saved requests of the hero, one per protocol, with the scene each opens.
const PROTOCOLS: [(&str, &str); 6] = [
    ("Orders/create order", "http"),
    ("Live/echo stream", "grpc"),
    ("Live/barista chat", "ws"),
    ("Live/order status", "sse"),
    ("Live/machine sensors", "mqtt"),
    ("Live/suggest drink", "mcp"),
];

struct Servers {
    shop: shop::Shop,
    grpc: grpc_echo::GrpcEcho,
    ws: ws_echo::WsEcho,
    mqtt: MqttBroker,
    ca: Vec<u8>,
    _rt: tokio::runtime::Runtime,
}

fn servers() -> Servers {
    let rt = tokio::runtime::Runtime::new().must();
    let certs = tls::generate().must();
    let (shop, grpc, ws, mqtt) = rt.block_on(async {
        (
            shop::start(&certs).await.must(),
            grpc_echo::start().await.must(),
            ws_echo::start().await.must(),
            MqttBroker::start().await.must(),
        )
    });
    Servers {
        shop,
        grpc,
        ws,
        mqtt,
        ca: certs.ca_pem,
        _rt: rt,
    }
}

/// The collection of the page: a coffee shop with every protocol.
fn collection(dir: &std::path::Path, s: &Servers) {
    sendito_store::init::init(dir).must();
    std::fs::write(dir.join(".sendito/ca.pem"), &s.ca).must();
    write(
        dir,
        ".sendito/config.toml",
        &format!(
            "[collection]\nname = \"moka\"\n\n[http.tls]\nca = \".sendito/ca.pem\"\n\n\
             [mcp.servers.moka]\nurl = \"{}/mcp\"\n",
            s.shop.url()
        ),
    );
    write(
        dir,
        ".sendito/environments/local.toml",
        &format!(
            "[variables]\nbase_url = \"{}\"\ngrpc = \"{}\"\nws = \"{}\"\nmqtt = \"{}\"\n\
             token = {{ source = \"local\" }}\nsigning_key = {{ source = \"keychain\" }}\n",
            s.shop.url(),
            s.grpc.target(),
            s.ws.url(""),
            s.mqtt.url()
        ),
    );
    write(
        dir,
        ".sendito/environments/production.toml",
        "production = true\n\n[variables]\nbase_url = \"https://api.moka.example\"\n",
    );
    write(
        dir,
        ".sendito/secrets.toml",
        "[local]\ntoken = \"moka-demo-token\"\n",
    );
    let bearer = "[auth]\ntype = \"bearer\"\ntoken = \"{{token}}\"\n";
    write(
        dir,
        "Menu/list menu.toml",
        &format!("kind = \"http\"\nmethod = \"GET\"\nurl = \"{{{{base_url}}}}/menu\"\n\n{bearer}"),
    );
    write(
        dir,
        "Orders/create order.toml",
        &format!(
            "kind = \"http\"\nmethod = \"POST\"\nurl = \"{{{{base_url}}}}/orders\"\n\n\
             [[headers]]\nname = \"Idempotency-Key\"\nvalue = \"{{{{$uuid}}}}\"\n\n{bearer}\n\
             [body]\ntype = \"json\"\ntext = '''\n{{\n  \"pickup\": \"Ana\",\n  \"items\": [\n    \
             {{ \"sku\": \"flat-white\", \"qty\": 2 }},\n    {{ \"sku\": \"cardamom-bun\", \"qty\": 1 }}\n  \
             ]\n}}\n'''\n\n[[scripts.extract]]\nvar = \"order_id\"\nfrom = \"jsonpath\"\nexpr = \"$.id\"\n\n\
             [[scripts.assert]]\nfrom = \"status\"\nop = \"eq\"\nvalue = \"201\"\n\n\
             [[scripts.assert]]\nfrom = \"jsonpath\"\nexpr = \"$.total\"\nop = \"eq\"\nvalue = \"12.75\"\n"
        ),
    );
    write(
        dir,
        "Orders/get order.toml",
        "kind = \"http\"\nmethod = \"GET\"\nurl = \"{{base_url}}/orders/{{order_id}}\"\n",
    );
    write(
        dir,
        "Orders/cancel order.toml",
        "kind = \"http\"\nmethod = \"DELETE\"\nurl = \"{{base_url}}/orders/{{order_id}}\"\n",
    );
    write(
        dir,
        "Live/order status.toml",
        "kind = \"sse\"\nurl = \"{{base_url}}/orders/ord_1042/events\"\n",
    );
    write(
        dir,
        "Live/barista chat.toml",
        "kind = \"websocket\"\nurl = \"{{ws}}/echo\"\nmessages = '''\n[\n  \
         \"Two flat whites, please.\",\n  { \"text\": \"Oat milk in one of them\" },\n  \
         \"And a cardamom bun!\"\n]\n'''\n\n[options]\ndeadline_ms = 700\n",
    );
    write(
        dir,
        "Live/machine sensors.toml",
        "kind = \"mqtt\"\nurl = \"{{mqtt}}\"\nclient_id = \"moka-bar\"\n\n[options]\ndeadline_ms = 700\n\n\
         [[subscriptions]]\ntopic = \"moka/+/temperature\"\nqos = 1\n\n\
         [[publish]]\ntopic = \"moka/boiler/temperature\"\npayload = '{\"celsius\":93.4}'\nqos = 1\n\n\
         [[publish]]\ntopic = \"moka/fridge/temperature\"\npayload = '{\"celsius\":4.1}'\nqos = 1\n\n\
         [[publish]]\ntopic = \"moka/grinder/temperature\"\npayload = '{\"celsius\":31.0}'\nqos = 1\n",
    );
    write(
        dir,
        "Live/suggest drink.toml",
        "kind = \"mcp\"\nserver = \"moka\"\ntool = \"suggest_drink\"\narguments = '''\n{\n  \
         \"hour\": 9,\n  \"mood\": \"monday\"\n}\n'''\n",
    );
    write(
        dir,
        "Live/echo stream.toml",
        "kind = \"grpc\"\ntarget = \"{{grpc}}\"\nservice = \"sendito.test.v1.Echo\"\n\
         method = \"ServerStream\"\nmessage = '''\n{\n  \"text\": \"one flat white\",\n  \
         \"repeat\": 4,\n  \"delay_ms\": 90\n}\n'''\n",
    );
}

fn harness(s: &Servers, w: u16, h: u16) -> Harness {
    let mut h = Harness::with(w, h, |d| collection(d, s));
    h.app.set_env(Some("local".into()));
    h.app.layout.sidebar_visible = w >= 100;
    h
}

/// Opens a saved request and, on a narrow screen, hides the tree again.
fn open_request(h: &mut Harness, rel: &str) {
    let wide = h.app.layout.sidebar_visible;
    open(h, rel.rsplit('/').next().unwrap_or(rel));
    h.app.layout.sidebar_visible = wide;
    if wide {
        for folder in ["Live", "Menu", "Orders"] {
            h.app.tree.select_rel(folder);
            h.app.tree.expand();
        }
        h.app.tree.select_rel(rel);
    }
    h.app.focus = sendito_ui::app::Focus::ReqBody;
    h.draw();
}

/// The heavy or solid form that a theme with heavy focus borders draws.
fn heavy(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "─" => "━",
        "│" => "┃",
        "╭" => "┏",
        "╮" => "┓",
        "╰" => "┗",
        "╯" => "┛",
        "┃" => "█",
        _ => return None,
    })
}

/// The styles of all the scenes. A style is one entry per theme.
struct Styles {
    themes: Vec<Theme>,
    index: HashMap<Vec<String>, usize>,
}

impl Styles {
    fn new() -> Self {
        let registry = Registry::builtin();
        // `auto` follows the terminal and `ansi` uses the colors of the terminal.
        let themes = BUILTIN
            .iter()
            .filter(|n| !["auto", "ansi"].contains(n))
            .map(|n| registry.theme_full(n))
            .collect();
        Styles {
            themes,
            index: HashMap::new(),
        }
    }

    /// The current screen as rows of `[text, [length, style, …]]`.
    fn rows(&mut self, h: &mut Harness) -> Vec<String> {
        let kept = h.app.theme.clone();
        let buffers: Vec<_> = self
            .themes
            .iter()
            .map(|t| {
                h.app.theme = t.clone();
                h.draw();
                h.term.backend().buffer().clone()
            })
            .collect();
        h.app.theme = kept;
        h.draw();
        // The text comes from a theme with light borders.
        let light = self.themes.iter().position(|t| !t.heavy_focus).must();
        let area = buffers[light].area;
        (0..area.height)
            .map(|y| {
                let mut text = String::new();
                let mut runs: Vec<usize> = Vec::new();
                for x in 0..area.width {
                    let symbol = buffers[light][(x, y)].symbol();
                    assert_eq!(symbol.chars().count(), 1, "one character per cell");
                    text.push_str(symbol);
                    let key = buffers
                        .iter()
                        .zip(&self.themes)
                        .map(|(b, t)| cell(&b[(x, y)], symbol, t))
                        .collect();
                    let next = self.index.len();
                    let id = *self.index.entry(key).or_insert(next);
                    match runs.last() {
                        Some(last) if *last == id => {
                            let n = runs.len() - 2;
                            runs[n] += 1;
                        }
                        _ => runs.extend([1, id]),
                    }
                }
                json!([text, runs]).to_string()
            })
            .collect()
    }

    fn save(&self) {
        let dir = site_dir();
        let mut styles = vec![""; self.index.len()];
        for (i, theme) in self.themes.iter().enumerate() {
            for (key, id) in &self.index {
                styles[*id] = &key[i];
            }
            save(
                &format!("frames/theme-{}.json", theme.name),
                &json!(styles).to_string(),
            );
        }
        let mut css = String::from(
            "/* The app's built-in themes as CSS variables. Generated by `make site-frames`. */\n",
        );
        for theme in &self.themes {
            let scheme = if theme.light { "light" } else { "dark" };
            write!(
                css,
                "[data-theme=\"{}\"]{{color-scheme:{scheme}",
                theme.name
            )
            .must();
            for (token, _) in TOKENS {
                let color = common::color_text(theme.color(token).must());
                write!(css, ";--{}:{color}", token.replace('_', "-")).must();
            }
            css.push_str("}\n");
        }
        std::fs::write(dir.join("themes.css"), css).must();
    }
}

/// One cell as `<fg><bg><flags>`: six hex digits each, then the attributes.
/// The flag `H` says that this theme draws the heavy form of the symbol.
fn cell(c: &ratatui::buffer::Cell, symbol: &str, theme: &Theme) -> String {
    // A cell without a color has the terminal's own: here, the theme's.
    let hex = |color, own| {
        let text = common::color_text(if color == Color::Reset { own } else { color });
        assert!(text.starts_with('#'), "not an RGB color: {text}");
        text[1..].to_string()
    };
    let mut flags = common::flags_text(c.modifier);
    // A running request shows a clock: its digits move between two redraws.
    let clock = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
    if c.symbol() != symbol && !(clock(symbol) && clock(c.symbol())) {
        assert_eq!(
            heavy(symbol),
            Some(c.symbol()),
            "a theme changed the text: {symbol:?}"
        );
        flags.push('H');
    }
    let bg = hex(c.bg, theme.bg);
    // A blank cell shows no text color: fewer styles.
    let fg = if symbol == " " && !flags.contains(['u', 'r', 'x']) {
        flags.clear();
        bg.clone()
    } else {
        hex(c.fg, theme.fg)
    };
    format!("{fg}{bg}{flags}")
}

fn site_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../site")
}

fn save(name: &str, text: &str) {
    let path = site_dir().join(name);
    std::fs::create_dir_all(path.parent().must()).must();
    std::fs::write(path, format!("{text}\n")).must();
}

/// A part of the screen that the visitor can click, and the state it opens.
type Spots<'a> = &'a dyn Fn(&Hit) -> Option<String>;

struct Scene {
    name: String,
    size: (u16, u16),
    rows: Vec<String>,
    row_index: HashMap<String, usize>,
    states: serde_json::Map<String, Value>,
    /// The states that a send goes through: the name and its time in ms.
    play: Vec<(String, u32)>,
}

impl Scene {
    fn new(name: &str, size: (u16, u16)) -> Self {
        Scene {
            name: name.into(),
            size,
            rows: Vec::new(),
            row_index: HashMap::new(),
            states: serde_json::Map::new(),
            play: Vec::new(),
        }
    }

    fn state(&mut self, st: &mut Styles, h: &mut Harness, name: &str, spots: Spots) {
        // The status text goes away with time, and the redraws take time.
        h.app.status = None;
        let start = Instant::now();
        h.draw();
        let rows: Vec<usize> = st
            .rows(h)
            .into_iter()
            .map(|row| {
                *self.row_index.entry(row).or_insert_with_key(|row| {
                    self.rows.push(row.clone());
                    self.rows.len() - 1
                })
            })
            .collect();
        // The clock of a running request does not count the recording.
        if let Some(r) = h.app.tab_mut().and_then(|t| t.running.as_mut()) {
            r.started += start.elapsed();
        }
        let mut state = json!({ "rows": rows });
        if let Some((x, y)) = h.app.last_cursor {
            state["cursor"] = json!([x, y]);
        }
        let spots: Vec<Value> = h
            .app
            .hits
            .iter()
            .filter_map(|(r, hit)| Some(json!([r.x, r.y, r.width, r.height, spots(hit)?])))
            .collect();
        if !spots.is_empty() {
            state["spots"] = json!(spots);
        }
        self.states.insert(name.into(), state);
    }

    /// A state that a send shows for `ms`.
    fn step(&mut self, st: &mut Styles, h: &mut Harness, ms: u32, spots: Spots) {
        let name = format!("play-{}", self.play.len());
        self.state(st, h, &name, spots);
        self.play.push((name, ms));
    }

    fn save(&self, size: &str) {
        let text = format!(
            "{{\"size\":{},\n\"play\":{},\n\"rows\":[{}],\n\"states\":{}}}",
            json!([self.size.0, self.size.1]),
            json!(self.play),
            self.rows.join(",\n"),
            Value::Object(self.states.clone())
        );
        save(&format!("frames/{}-{size}.json", self.name), &text);
    }
}

/// Handles one message of a running request. Returns whether one came.
fn next_message(h: &mut Harness) -> bool {
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        if let Ok(m) = h.app.rx.try_recv() {
            h.app.on_msg(m);
            h.draw();
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// The clicks that work in every hero scene: Send, and the tree rows of the
/// other protocols.
fn common_spot(rows: &[sendito_ui::tree::Row], hit: &Hit) -> Option<String> {
    match hit {
        Hit::Bar(2) => Some("send".into()),
        Hit::TreeRow(i) => {
            let rel = &rows.get(*i)?.rel;
            let (_, scene) = PROTOCOLS
                .iter()
                .find(|(name, _)| rel.strip_suffix(".toml").unwrap_or(rel) == *name)?;
            Some(format!("scene:{scene}"))
        }
        _ => None,
    }
}

/// HTTP: every request tab with every response tab, before and after the send.
fn http_scene(st: &mut Styles, s: &Servers, size: Size) {
    let mut sc = Scene::new("http", (size.1, size.2));
    let mut h = harness(s, size.1, size.2);
    open_request(&mut h, "Orders/create order");
    let rows = h.app.tree.rows.clone();
    let body = 2;
    let tabs = 0..6;
    for tab in tabs.clone() {
        h.app.tab_mut().must().req_tab = tab;
        let spots = |hit: &Hit| match hit {
            Hit::ReqTab(i) if *i < 6 => Some(format!("ready-{i}")),
            _ => common_spot(&rows, hit),
        };
        sc.state(st, &mut h, &format!("ready-{tab}"), &spots);
    }
    h.app.tab_mut().must().req_tab = body;
    h.key("f5");
    for _ in 0..6 {
        sc.step(st, &mut h, 80, &|_| None);
        h.app.anim_frame += 1;
    }
    drop(h);
    // The result comes from a send that nothing slows down.
    let mut h = harness(s, size.1, size.2);
    open_request(&mut h, "Orders/create order");
    h.key("f5");
    h.wait_idle(10);
    for tab in tabs {
        for resp in 0..4 {
            h.app.tab_mut().must().req_tab = tab;
            h.app.tab_mut().must().resp_tab = resp;
            let spots = |hit: &Hit| match hit {
                Hit::ReqTab(i) if *i < 6 => Some(format!("done-{i}-{resp}")),
                Hit::RespTab(i) if *i < 4 => Some(format!("done-{tab}-{i}")),
                _ => common_spot(&rows, hit),
            };
            sc.state(st, &mut h, &format!("done-{tab}-{resp}"), &spots);
        }
    }
    sc.play.push((format!("done-{body}-0"), 0));
    sc.save(size.0);
}

/// The screen without its clock and spinner, to find the steps of a session.
fn still(h: &mut Harness) -> String {
    let moves = |c: &char| c.is_ascii_digit() || ('\u{2800}'..='\u{28ff}').contains(c);
    h.screen().chars().filter(|c| !moves(c)).collect()
}

/// A session: one state for each message that changes the screen.
fn session_scene(st: &mut Styles, s: &Servers, size: Size, rel: &str, name: &str) {
    let mut sc = Scene::new(name, (size.1, size.2));
    let start = || {
        let mut h = harness(s, size.1, size.2);
        open_request(&mut h, rel);
        // The tab with the messages or the arguments of the request.
        h.app.tab_mut().must().req_tab = usize::from(["ws", "mqtt", "mcp"].contains(&name));
        h
    };
    let mut h = start();
    let rows = h.app.tree.rows.clone();
    sc.state(st, &mut h, "ready", &|hit| common_spot(&rows, hit));
    h.key("f5");
    sc.step(st, &mut h, 240, &|_| None);
    let mut last = still(&mut h);
    while h.app.is_busy() && next_message(&mut h) {
        let now = still(&mut h);
        if now != last && h.app.is_busy() {
            sc.step(st, &mut h, 260, &|_| None);
            last = now;
        }
    }
    drop(h);
    // The result comes from a session that nothing slows down.
    let mut h = start();
    h.key("f5");
    h.wait_idle(10);
    let shown = h.app.tab().must().resp_tab;
    let tabs: Vec<usize> = h
        .app
        .hits
        .iter()
        .filter_map(|(_, hit)| match hit {
            Hit::RespTab(i) => Some(*i),
            _ => None,
        })
        .collect();
    for tab in &tabs {
        h.app.tab_mut().must().resp_tab = *tab;
        let spots = |hit: &Hit| match hit {
            Hit::RespTab(i) => Some(format!("done-{i}")),
            _ => common_spot(&rows, hit),
        };
        sc.state(st, &mut h, &format!("done-{tab}"), &spots);
    }
    sc.play.push((format!("done-{shown}"), 0));
    sc.save(size.0);
}

/// The jq filter: the body changes while the expression is typed.
fn jq_scene(st: &mut Styles, s: &Servers, size: Size) {
    let mut sc = Scene::new("jq", (size.1, size.2));
    let mut h = harness(s, size.1, size.2);
    open_request(&mut h, "Menu/list menu");
    h.key("f5");
    h.wait_idle(10);
    h.key("ctrl+w j");
    sc.step(st, &mut h, 900, &|_| None);
    h.key("j");
    let expr = ".items[] | select(.available) | .sku";
    for (i, ch) in expr.chars().enumerate() {
        h.type_text(&ch.to_string());
        h.app.complete = None;
        // Show the steps where the filter is valid, and some of the typing.
        let last = i + 1 == expr.len();
        if i % 3 == 2 || last {
            sc.step(st, &mut h, if last { 0 } else { 110 }, &|_| None);
        }
    }
    sc.save(size.0);
}

/// The environment editor: secret values are masked.
fn secrets_scene(st: &mut Styles, s: &Servers, size: Size) {
    let mut sc = Scene::new("secrets", (size.1, size.2));
    let mut h = harness(s, size.1, size.2);
    open_request(&mut h, "Orders/create order");
    h.key("ctrl+w V");
    h.settle();
    sc.step(st, &mut h, 0, &|_| None);
    sc.save(size.0);
}

/// The timing of a request over TLS.
fn timing_scene(st: &mut Styles, s: &Servers, size: Size) {
    let mut sc = Scene::new("timing", (size.1, size.2));
    let mut h = harness(s, size.1, size.2);
    open_request(&mut h, "Orders/create order");
    h.key("f5");
    h.wait_idle(10);
    h.app.tab_mut().must().resp_tab = 2;
    h.key("ctrl+w j");
    sc.step(st, &mut h, 0, &|_| None);
    sc.save(size.0);
}

/// The import of a Postman collection and its report.
fn import_scene(st: &mut Styles, s: &Servers, size: Size) {
    let mut sc = Scene::new("import", (size.1, size.2));
    let mut h = harness(s, size.1, size.2);
    let name = "acme.postman_collection.json";
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name);
    std::fs::copy(fixture, h.dir.path().join(name)).must();
    h.key("ctrl+w i");
    h.paste(name);
    h.settle();
    sc.step(st, &mut h, 1100, &|_| None);
    h.key("f5");
    h.settle();
    sc.step(st, &mut h, 0, &|_| None);
    sc.save(size.0);
}

#[test]
#[ignore]
fn frames() {
    let s = servers();
    let mut st = Styles::new();
    for size in HERO {
        http_scene(&mut st, &s, size);
        for (rel, name) in PROTOCOLS.into_iter().skip(1) {
            session_scene(&mut st, &s, size, rel, name);
        }
    }
    for size in FEATURE {
        jq_scene(&mut st, &s, size);
        secrets_scene(&mut st, &s, size);
        timing_scene(&mut st, &s, size);
        import_scene(&mut st, &s, size);
    }
    st.save();
}
