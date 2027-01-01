//! Local smart home connections. Only the setup window can enrol a device.
//! An order can name a selection, never an address, token or service.

use crate::vault::{Vault, TOKEN};
use crate::pattern::Regex;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, net::IpAddr, sync::LazyLock, time::Duration};

pub const TOOL: &str = "smart_home";
const SETUP: &str = "No smart home is connected yet. Shall I open smart home?";

pub fn definition() -> Value {
    json!({"type":"function","function":{"name":TOOL,
        "description":"Open smart home setup, list selected devices, read a sensor or control a named light, plug, switch, fan, thermostat, blind or scene. Never ask for a token in chat.",
        "parameters":{"type":"object","required":["action"],"additionalProperties":false,"properties":{
            "action":{"type":"string","enum":["setup","list","status","on","off","brightness","color","speed","temperature","open","close","stop","activate"]},
            "target":{"type":"string","description":"The selected device's spoken name, or all lights"},
            "percent":{"type":"integer","minimum":0,"maximum":100},
            "by":{"type":"integer","minimum":-100,"maximum":100,"description":"brightness: brighter by so many percent than now, or darker (below 0)"},
            "color":{"type":"string","description":"Light color in English or German"},
            "degrees":{"type":"number","description":"Thermostat target in the hub's own unit"}
        }}
    }})
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Assistant,
    Wled,
    Shelly,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Assistant => "Home Assistant",
            Self::Wled => "WLED",
            Self::Shelly => "Shelly Gen 2+",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Home {
    pub kind: Kind,
    pub url: String,
    token: String,
    mac: String,
    pub devices: BTreeMap<String, Selection>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Selection {
    pub name: String,
    /// Only relays explicitly identified as lights join "all lights".
    pub lamp: bool,
}

#[derive(Deserialize)]
pub struct Device {
    pub entity_id: String,
    state: String,
    #[serde(default)]
    attributes: Value,
}

fn origin(address: &str) -> Result<String, String> {
    let hint = "Enter a local address and port, without a path, login or query.";
    let address = address.trim();
    let url = if address.contains("://") { Url::parse(address) } else { Url::parse(&format!("http://{address}")) }.map_err(|_| hint)?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(url.path(), "/" | "/api" | "/api/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(hint.into());
    }
    Ok(url.origin().ascii_serialization())
}

fn local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => v.is_private() || v.is_loopback(),
        IpAddr::V6(v) => v.is_unique_local() || v.is_loopback(),
    }
}

const OFFLINE: &str = "No reply. Check the local address and network connection.";
const CHANGED: &str = "That device has changed or is missing. Check the selection in Smart Home.";
const PASSWORD: &str = "Check the local device password in Smart Home.";

/// Browse only the Gen 2+ service, on request. Only the address the user
/// chooses is contacted. An mDNS announcement alone never grants control.
pub async fn nearby() -> Result<BTreeMap<String, String>, String> {
    if guarded() {
        return Err(crate::tools::NOT_CARRIED_OUT.into());
    }
    let daemon = mdns_sd::ServiceDaemon::new().map_err(|_| "Local discovery unavailable. Enter the device IP.")?;
    let mut found = BTreeMap::new();
    let events = daemon.browse("_shelly._tcp.local.");
    if let Ok(events) = events {
        let until = tokio::time::Instant::now() + Duration::from_secs(3);
        while let Ok(Ok(event)) = tokio::time::timeout_at(until, events.recv_async()).await {
            if let mdns_sd::ServiceEvent::ServiceResolved(info) = event {
                for ip in info.get_addresses_v4().into_iter().filter(|ip| ip.is_private()) {
                    let port = info.get_port();
                    let url = if port == 80 { format!("http://{ip}") } else { format!("http://{ip}:{port}") };
                    found.insert(url, info.get_hostname().trim_end_matches('.').to_owned());
                }
            }
        }
    }
    let _ = daemon.shutdown();
    if found.is_empty() {
        return Err("No Shelly found. Check the Wi-Fi network or enter its address below.".into());
    }
    Ok(found)
}

impl Home {
    pub fn has_token(&self) -> bool {
        !self.token.is_empty()
    }

    pub fn load(vault: &Vault) -> Vec<Self> {
        vault.token(TOOL).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// A blank field can only reuse the token at its original address. Changing
    /// the hub also clears the selection, even if the new one has similar names.
    pub fn connection(saved: &[Self], kind: Kind, address: &str, token: &str) -> Result<Self, String> {
        let url = origin(address)?;
        let mut home = saved.iter().find(|h| h.url == url && h.kind == kind).cloned().unwrap_or_else(|| Self {
            kind,
            url,
            token: String::new(),
            mac: String::new(),
            devices: BTreeMap::new(),
        });
        if kind == Kind::Shelly && !token.is_empty() {
            home.token = token.to_owned();
        } else if kind == Kind::Assistant {
            if !token.trim().is_empty() {
                home.token = token.trim().to_owned();
            }
            if home.token.is_empty() || !home.token.bytes().all(|c| c.is_ascii_graphic()) {
                return Err("Paste a long-lived access token from your Home Assistant profile.".into());
            }
        }
        Ok(home)
    }

    pub fn save(&self, vault: &Vault, forget: bool) -> Result<(), String> {
        let mut links = Self::load(vault);
        links.retain(|h| !(h.kind == self.kind && (h.url == self.url || !self.mac.is_empty() && h.mac == self.mac)));
        if !forget {
            if self.devices.is_empty() {
                return Err("Choose at least one device.".into());
            }
            links.push(self.clone());
        }
        let mut names = std::collections::HashSet::new();
        for Selection { name, .. } in links.iter().flat_map(|h| h.devices.values()) {
            if key(name).is_empty() || all_lights(name) {
                return Err("Give each device a name. 'All lights' is reserved for the group.".into());
            }
            if !names.insert(key(name)) {
                return Err(format!("Give each device a unique spoken name. There are two named {name}."));
            }
        }
        if links.is_empty() {
            vault.clear_secret(TOOL, TOKEN);
            return Ok(());
        }
        vault.set_secret(TOOL, TOKEN, &serde_json::to_string(&links).map_err(|_| "Couldn't save the connection.")?)
    }

    /// Pin the checked LAN addresses for the whole call, including readback.
    async fn client(&self) -> Result<Client, String> {
        let url = Url::parse(&self.url).map_err(|_| OFFLINE)?;
        let host = url.host_str().ok_or(OFFLINE)?.trim_matches(['[', ']']);
        let port = url.port_or_known_default().ok_or(OFFLINE)?;
        let addresses = tokio::time::timeout(Duration::from_secs(3), tokio::net::lookup_host((host, port))).await.map_err(|_| OFFLINE)?.map_err(|_| OFFLINE)?;
        let lan: Vec<_> = addresses.filter(|a| local(a.ip())).collect();
        if lan.is_empty() {
            return Err("Smart Home needs a private address on this network.".into());
        }
        Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).resolve_to_addrs(host, &lan).timeout(Duration::from_secs(5)).build().map_err(|_| OFFLINE.into())
    }

    async fn request<T: serde::de::DeserializeOwned>(&self, client: &Client, path: &str, body: Option<&Value>) -> Result<T, String> {
        let url = format!("{}/{path}", self.url);
        let request = || match body {
            Some(body) => client.post(&url).json(body),
            None => client.get(&url),
        };
        // Never repeat a server's response body or request headers in speech or logs.
        let req = if self.kind == Kind::Assistant { request().bearer_auth(&self.token) } else { request() };
        let mut reply = req.send().await.map_err(|_| OFFLINE)?;
        if reply.status() == 401 && self.kind == Kind::Shelly && !self.token.is_empty() {
            let header = reply.headers().get(reqwest::header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok()).ok_or(PASSWORD)?;
            let mut challenge = digest_auth::parse(header).map_err(|_| PASSWORD)?;
            if challenge.algorithm.algo != digest_auth::AlgorithmType::SHA2_256 || !self.mac.is_empty() && !challenge.realm.to_ascii_lowercase().ends_with(&self.mac) {
                return Err(CHANGED.into());
            }
            let uri = format!("/{path}");
            let context = match body {
                Some(b) => digest_auth::AuthContext::new_post("admin", self.token.as_str(), uri, Some(b.to_string().into_bytes())),
                None => digest_auth::AuthContext::new("admin", self.token.as_str(), uri),
            };
            let auth = challenge.respond(&context).map_err(|_| PASSWORD)?;
            reply = request().header(reqwest::header::AUTHORIZATION, auth.to_header_string()).send().await.map_err(|_| OFFLINE)?;
        }
        match reply.status().as_u16() {
            200 => {}
            401 | 403 if self.kind == Kind::Assistant => return Err("Home Assistant denied access. Check the token and its permissions.".into()),
            401 | 403 if self.kind == Kind::Shelly => return Err(PASSWORD.into()),
            401 | 403 => return Err("This device needs a login. Connect it through Home Assistant.".into()),
            404 => return Err("Device or action missing. Check the type and address in Smart Home.".into()),
            code => return Err(format!("{} declined the request (HTTP {code}).", self.kind.label())),
        }
        let mut data = Vec::new();
        while let Some(bytes) = reply.chunk().await.map_err(|_| OFFLINE)? {
            if data.len() + bytes.len() > 16 * 1024 * 1024 {
                return Err("The device sent too much data.".into());
            }
            data.extend_from_slice(&bytes);
        }
        serde_json::from_slice(&data).map_err(|_| format!("I couldn't read the {} reply.", self.kind.label()))
    }

    // Direct devices can change address under DHCP. Pin their hardware ID at
    // enrolment and check it on the very connection used for each order.
    async fn snapshot(&self, client: &Client) -> Result<(String, Vec<Device>), String> {
        let (mac, mut devices) = match self.kind {
            Kind::Assistant => (String::new(), self.request(client, "api/states", None).await?),
            Kind::Wled => {
                let reply: Value = self.request(client, "json/si", None).await?;
                let info = &reply["info"];
                let device = Device::wled(&reply["state"], info["name"].as_str().unwrap_or("WLED"))?;
                (hardware_id(info)?, vec![device])
            }
            Kind::Shelly => {
                let reply: Value = self.request(client, "rpc/Shelly.GetStatus", None).await?;
                let devices = reply.as_object().ok_or(CHANGED)?.iter().filter_map(|(id, v)| Device::shelly(id, v)).collect();
                (hardware_id(&reply["sys"])?, devices)
            }
        };
        if !self.mac.is_empty() && mac != self.mac {
            return Err("A different device is using that address. Check Smart Home before trying again.".into());
        }
        devices.retain(Device::supported);
        devices.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
        Ok((mac, devices))
    }

    pub async fn discover(&mut self) -> Result<Vec<Device>, String> {
        let (mac, devices) = self.snapshot(&self.client().await?).await?;
        self.mac = mac;
        Ok(devices)
    }
}

fn hardware_id(info: &Value) -> Result<String, String> {
    let mac = info["mac"].as_str().unwrap_or("").replace(':', "").to_ascii_lowercase();
    if mac.len() != 12 || !mac.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("The device didn't report a hardware ID.".into());
    }
    Ok(mac)
}

impl Device {
    // Translate the two direct protocols into the same readings and supported
    // controls as a hub device. No service or endpoint comes from the speaker.
    fn wled(state: &Value, name: &str) -> Result<Self, String> {
        let on = state["on"].as_bool().ok_or(CHANGED)?;
        Ok(Self {
            entity_id: "light.wled".into(),
            state: if on { "on" } else { "off" }.into(),
            attributes: json!({"friendly_name":name, "brightness":state["bri"], "channel":state["mainseg"].as_u64().unwrap_or(0)}),
        })
    }

    fn shelly(id: &str, state: &Value) -> Option<Self> {
        let (kind @ ("switch" | "light"), index) = id.split_once(':')? else { return None };
        let channel = index.parse::<u8>().ok()?;
        if state["id"].as_u64()? != u64::from(channel) {
            return None;
        }
        let name = format!("Shelly {} {kind}", u16::from(channel) + 1);
        let brightness = state["brightness"].as_f64().map(|n| n * 255.0 / 100.0);
        Some(Self {
            entity_id: format!("{kind}.shelly_{channel}"),
            state: if state["output"].as_bool()? { "on" } else { "off" }.into(),
            attributes: json!({"friendly_name":name, "brightness":brightness, "channel":channel, "supported_color_modes":["brightness"]}),
        })
    }

    pub fn name(&self) -> &str {
        self.attributes["friendly_name"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&self.entity_id)
    }

    pub fn domain(&self) -> &str {
        self.entity_id.split_once('.').map_or("", |(domain, _)| domain)
    }

    fn supported(&self) -> bool {
        let Some((_, id)) = self.entity_id.split_once('.') else { return false };
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
            return false;
        }
        let class = self.attributes["device_class"].as_str().unwrap_or("");
        match self.domain() {
            "light" | "fan" | "scene" | "switch" | "climate" => true,
            "cover" => matches!(class, "blind" | "curtain" | "shade" | "shutter"),
            "sensor" => matches!(class, "temperature" | "humidity" | "power" | "energy" | "battery" | "illuminance" | "carbon_dioxide"),
            "binary_sensor" => matches!(class, "door" | "window" | "opening" | "motion" | "occupancy" | "moisture"),
            _ => false,
        }
    }

    pub fn reading(&self) -> String {
        let a = &self.attributes;
        if matches!(self.state.as_str(), "unavailable" | "unknown") && self.domain() != "scene" {
            return self.state.clone();
        }
        let on = self.state == "on";
        match self.domain() {
            "light" if on && a["brightness"].is_number() => format!("on at {:.0}%", a["brightness"].as_f64().unwrap_or_default() * 100.0 / 255.0),
            "fan" if on && a["percentage"].is_number() => format!("on at {}%", a["percentage"]),
            "climate" if a["temperature"].is_number() => format!("{}, set to {} degrees", self.state, a["temperature"]),
            "sensor" => format!("{} {}", self.state, a["unit_of_measurement"].as_str().unwrap_or("")).trim_end().to_owned(),
            "binary_sensor" => match a["device_class"].as_str().unwrap_or("") {
                "motion" | "occupancy" => {
                    if on {
                        "detected"
                    } else {
                        "clear"
                    }
                }
                "moisture" => {
                    if on {
                        "wet"
                    } else {
                        "dry"
                    }
                }
                _ => {
                    if on {
                        "open"
                    } else {
                        "closed"
                    }
                }
            }
            .into(),
            "scene" if self.state != "unavailable" => "scene".into(),
            _ => self.state.clone(),
        }
    }

    /// Only actual Home Assistant services actuate equipment. Never write a
    /// synthetic state or send an action to a different kind of device.
    fn service(&self, args: &Value) -> Result<(&'static str, Value), String> {
        let a = &self.attributes;
        if self.state == "unavailable" || self.state == "unknown" && self.domain() != "scene" {
            return Err(format!("{} is unavailable.", self.name()));
        }
        let level = || args["percent"].as_u64().filter(|n| *n <= 100).ok_or("Choose a whole percentage from 0 to 100.");
        let modes = a["supported_color_modes"].as_array();
        let dims = || if modes.is_some_and(|m| m.iter().all(|v| v == "onoff")) { Err(format!("{} cannot dim.", self.name())) } else { Ok(()) };
        let action = args["action"].as_str().unwrap_or("");
        let mut data = json!({});
        let service = match (self.domain(), action) {
            ("light" | "switch" | "fan", "on") => "turn_on",
            ("light" | "switch" | "fan", "off") => "turn_off",
            // (From how bright it is now: never quite out, and one that is off gets no darker.)
            ("light", "brightness") if args["by"].is_i64() => {
                dims()?;
                let by = args["by"].as_i64().unwrap_or(0).clamp(-100, 100);
                let now = if self.state == "on" { a["brightness"].as_f64().map_or(100, |b| (b * 100.0 / 255.0).round() as i64) } else { 0 };
                if now == 0 && by <= 0 {
                    "turn_off"
                } else {
                    data["brightness_pct"] = json!((now + by).clamp(5, 100));
                    "turn_on"
                }
            }
            ("light", "brightness") if level()? == 0 => "turn_off",
            ("light", "brightness") => {
                dims()?;
                data["brightness_pct"] = json!(level()?);
                "turn_on"
            }
            ("light", "color") => {
                if modes.is_some_and(|m| !m.iter().any(|v| matches!(v.as_str(), Some("hs" | "xy" | "rgb" | "rgbw" | "rgbww")))) {
                    return Err(format!("{} doesn't support RGB colours.", self.name()));
                }
                let rgb = args["color"].as_str().and_then(crate::interface::parse_color).ok_or("Which colour should the light be?")?;
                data["rgb_color"] = json!(rgb);
                "turn_on"
            }
            ("fan", "speed") => {
                data["percentage"] = json!(level()?);
                "set_percentage"
            }
            ("climate", "temperature") => {
                let (Some(low), Some(high)) = (a["min_temp"].as_f64(), a["max_temp"].as_f64()) else {
                    return Err("The thermostat didn't report its temperature limits.".into());
                };
                let degrees = args["degrees"].as_f64().filter(|d| (low..=high).contains(d)).ok_or_else(|| format!("Choose a temperature between {low} and {high} degrees."))?;
                data["temperature"] = json!(degrees);
                "set_temperature"
            }
            ("cover", "open") => "open_cover",
            ("cover", "close") => "close_cover",
            ("cover", "stop") => "stop_cover",
            ("scene", "activate") => "turn_on",
            _ => return Err(format!("{} doesn't support that smart home command.", self.name())),
        };
        Ok((service, data))
    }
}

fn key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn all_lights(name: &str) -> bool {
    matches!(key(name).as_str(), "alllights" | "allthelights" | "allmylights" | "allelichter" | "allelampen")
}

/// A room name is often all the hub gives a device. "Kitchen lights" can
/// name the light called Kitchen, but never a plug with the same room name.
fn matches_device(target: &str, id: &str, selection: &Selection) -> bool {
    let name = key(&selection.name);
    if target == name || target == key(id) {
        return true;
    }
    let Some((domain, _)) = id.split_once('.') else { return false };
    let kinds: &[&str] = match if selection.lamp { "light" } else { domain } {
        "light" => &["lights", "light", "lamps", "lamp", "lightstrip", "strip", "lichter", "licht", "lampen", "lampe"],
        "switch" => &["smartplug", "plug", "switch", "socket", "outlet", "steckdose", "schalter"],
        "fan" => &["fan", "ventilator"],
        "climate" => &["thermostat", "heizung"],
        "cover" => &["blinds", "blind", "curtains", "curtain", "rollo", "rolladen", "rollladen", "jalousie", "jalousien"],
        "scene" => &["scene", "szene"],
        "sensor" | "binary_sensor" => &["sensor"],
        _ => return false,
    };
    if kinds.contains(&target) || domain == "scene" && kinds.iter().any(|k| name.strip_suffix(k) == Some(target)) {
        return true;
    }
    let Some(base) = kinds.iter().find_map(|k| target.strip_suffix(k)).filter(|n| !n.is_empty()) else { return false };
    base == name || kinds.iter().any(|k| name.strip_suffix(k) == Some(base))
}

impl Home {
    async fn read(&self, client: &Client, ids: &[&str]) -> Result<Vec<Device>, String> {
        if self.kind == Kind::Assistant && ids.len() == 1 {
            let device: Device = self.request(client, &format!("api/states/{}", ids[0]), None).await?;
            if device.entity_id != ids[0] || !device.supported() {
                return Err(CHANGED.into());
            }
            return Ok(vec![device]);
        }
        let (_, available) = self.snapshot(client).await?;
        let mut selected: BTreeMap<_, _> = available.into_iter().map(|d| (d.entity_id.clone(), d)).collect();
        ids.iter().map(|id| selected.remove(*id).ok_or_else(|| CHANGED.into())).collect()
    }

    async fn apply(&self, client: &Client, devices: &[Device], service: &str, mut data: Value) -> Result<Option<String>, String> {
        let first = &devices[0];
        let ids: Vec<_> = devices.iter().map(|d| d.entity_id.as_str()).collect();
        let on = service == "turn_on";
        match self.kind {
            Kind::Assistant => {
                let read_back = ids.len() == 1 && first.domain() != "scene" && data["rgb_color"].is_null();
                data["entity_id"] = if ids.len() > 1 { json!(ids) } else { json!(ids[0]) };
                let path = format!("api/services/{}/{service}", first.domain());
                let changed: Vec<Device> = self.request(client, &path, Some(&data)).await?;
                // This reply can contain unrelated state changes. A scene has
                // no on/off state, and slow equipment can still be moving.
                if !read_back {
                    return Ok(None);
                }
                if let Some(d) = changed.iter().find(|d| d.entity_id == ids[0]) {
                    return Ok(Some(d.reading()));
                }
            }
            Kind::Wled => {
                let mut body = json!({"on":on,"v":true});
                if let Some(percent) = data["brightness_pct"].as_u64() {
                    body["bri"] = json!((percent * 255 + 50) / 100);
                }
                if let Some(rgb) = data["rgb_color"].as_array() {
                    body["seg"] = json!([{"id":first.attributes["channel"], "col":[rgb], "fx":0}]);
                }
                let reply: Value = self.request(client, "json/state", Some(&body)).await?;
                if reply.get("error").is_some() || reply["success"] == false {
                    return Err("WLED declined the command.".into());
                }
                if let Ok(device) = Device::wled(&reply, first.name()) {
                    return Ok(Some(device.reading()));
                }
            }
            Kind::Shelly => {
                for device in devices {
                    let path = if device.domain() == "switch" { "rpc/Switch.Set" } else { "rpc/Light.Set" };
                    let mut body = json!({"id":device.attributes["channel"], "on":on});
                    if data["brightness_pct"].is_number() {
                        body["brightness"] = data["brightness_pct"].clone();
                    }
                    let reply: Value = self.request(client, path, Some(&body)).await?;
                    if reply.get("code").is_some() || reply.get("error").is_some() {
                        return Err("Shelly declined the command.".into());
                    }
                }
            }
        }
        if ids.len() == 1 {
            return Ok(self.read(client, &ids).await.ok().map(|d| d[0].reading()));
        }
        Ok(None)
    }
}

/// A group order means exactly the enrolled lights. Resolve the name across
/// connections and check every device before sending the first write.
async fn execute(homes: &[Home], args: &Value) -> Result<String, String> {
    if homes.iter().all(|h| h.devices.is_empty()) {
        return Err(SETUP.into());
    }
    if args["action"] == "list" {
        let names: Vec<_> = homes.iter().flat_map(|h| h.devices.values().map(|d| d.name.as_str())).collect();
        return Ok(crate::kit::say(names.join("\n"), format!("Your devices include {}.", names[..names.len().min(6)].join(", "))));
    }
    let target = key(args["target"].as_str().unwrap_or(""));
    if target.is_empty() {
        return Err("Which smart home device?".into());
    }
    let all = all_lights(&target);
    let mut selected = Vec::new();
    let mut count = 0;
    for home in homes {
        // A hub accepts a batch within one domain. A relay marked as a
        // light still needs switch.turn_on, never light.turn_on.
        let mut domains: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, d) in &home.devices {
            let (domain, _) = id.split_once('.').ok_or(CHANGED)?;
            let matched = if all { domain == "light" || domain == "switch" && d.lamp } else { matches_device(&target, id, d) };
            if matched {
                domains.entry(domain).or_default().push(id);
                count += 1;
            }
        }
        selected.extend(domains.into_values().map(|ids| (home, ids)));
    }
    if count == 0 {
        return Err("I couldn't match a selected device.".into());
    }
    if !all && count > 1 {
        return Err("Several selected devices match. Use a unique spoken name in Smart Home.".into());
    }
    let status = args["action"] == "status";
    let ready = futures_util::future::try_join_all(selected.into_iter().map(|(home, ids)| async move {
        let client = home.client().await?;
        let devices = home.read(&client, &ids).await?;
        let mut calls: Vec<(Vec<Device>, Option<(&str, Value)>)> = Vec::new();
        for d in devices {
            // (Lamps that shine differently get an order each when they are to be a bit darker.)
            let call = if status { None } else { Some(d.service(args)?) };
            match calls.iter_mut().find(|(_, same)| *same == call) {
                Some((devices, _)) => devices.push(d),
                None => calls.push((vec![d], call)),
            }
        }
        Ok::<_, String>((home, client, calls))
    }))
    .await?;
    let mut lines = Vec::new();
    for (home, client, calls) in ready {
        for (devices, command) in calls {
            let Some((service, data)) = command else {
                for d in devices {
                    lines.push(format!("{} is {}.", home.devices[&d.entity_id].name, d.reading()));
                }
                continue;
            };
            match home.apply(&client, &devices, service, data).await {
                Ok(state) if count == 1 => {
                    let name = &home.devices[&devices[0].entity_id].name;
                    return Ok(match state {
                        Some(state) => format!("{name} is {state}."),
                        None => format!("{} accepted the command for {name}.", home.kind.label()),
                    });
                }
                Ok(_) => {}
                Err(e) if count > 1 => return Err(format!("{e} Some lights may already have changed.")),
                Err(e) => return Err(e),
            }
        }
    }
    if status {
        Ok(crate::kit::say(lines.join("\n"), lines[..lines.len().min(5)].join(" ")))
    } else {
        Ok(format!("Command sent to {count} selected lights."))
    }
}

pub fn guarded() -> bool {
    crate::platform::hands_off() || crate::live_self_tester::dry() || crate::tools::silent_session()
}

pub async fn run(vault: &Vault, args: &Value) -> Result<String, String> {
    if args["action"] == "setup" {
        if !crate::gui::windows_supported() {
            return Err("Open Smart Home in the Integrations hub on the PC.".into());
        }
        crate::gui::open_integrations(Some(TOOL));
        return Ok("Smart Home is open.".into());
    }
    if guarded() {
        return Ok(crate::tools::NOT_CARRIED_OUT.into());
    }
    execute(&Home::load(vault), args).await
}

/// Whether what an order switches on is on (of several lamps: any of them).
pub async fn is_on(vault: &Vault, args: &Value) -> Result<bool, String> {
    if guarded() {
        return Err(crate::tools::NOT_CARRIED_OUT.into());
    }
    let told = execute(&Home::load(vault), &json!({ "action": "status", "target": args["target"] })).await?;
    Ok(told.contains(" is on"))
}

fn article(s: &str) -> &str {
    match s.split_once(' ') {
        Some(("the" | "my" | "den" | "die" | "das" | "der" | "meine" | "mein" | "meinen", rest)) => rest,
        _ => s,
    }
}

/// What is switched on and off, and never opened or closed.
static SWITCHED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\b(?:lights?|lamps?|plugs?|sockets?|outlets?|fans?)|licht(?:er)?|lampen?|beleuchtung|steckdosen?|\bstecker|ventilator)(?:$| (?:in|im|on|auf|am) )").unwrap());

static LAMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\b(?:lights?|lamps?|strip)|licht(?:er)?|lampen?|beleuchtung)$").unwrap());
/// ("Turn off the kitchen": its lights.)
static ROOM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:living ?room|bed ?room|dining ?room|kids ?room|kitchen|bath ?room|hallway|basement|(?:wohn|schlaf|ess|kinder|arbeits|gäste|bade)zimmer|bad|küche|flur|keller)$").unwrap()
});

/// "Dim the lights", "make the lamp a bit brighter", "turn the kitchen lights down", "mach das
/// Licht heller": by so much from how bright they are now.
fn dimmed(s: &str, explicit: bool) -> Option<Value> {
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r" (?:(?P<bit>a (?:little )?bit|a little|slightly|a touch|etwas|ein wenig|ein (?:kleines )?bisschen|leicht)|(?P<lot>a lot|much|way|far|viel|deutlich)|(?:by|um) (?P<n>\d{1,2})(?: ?(?:%|percent|prozent))?)(?: more| mehr)?( |$)").unwrap()
    });
    static STEP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:make|turn|mach|mache|dreh|drehe|stell|stelle) (?P<a>.+) (?:(?P<a_up>brighter|up|heller|hoch)|darker|dimmer|down(?: low)?|dunkler|runter)|(?:(?P<b_up>turn up|brighten(?: up)?|raise)|turn down|dim(?: down)?|darken|lower|dimm|dimme) (?P<b>.+?)(?: up| down| runter)?)$").unwrap()
    });
    // ("Lights at 50 percent", "turn the lamp down to 20". "Turn the lights down at 8" is a time.)
    static TO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:dim|lower|raise|change|bring|brighten|darken|turn|put|set|make|dimm|dimme|mach|mache|dreh|drehe|stell|stelle|setz|setze) )?(?P<name>.+?)(?P<step> (?:up|down|hoch|runter|brighter|darker|heller|dunkler))? (?P<to>at|on|to|auf) (?P<n>\d{1,3})(?P<unit> ?(?:%|percent|prozent))?$").unwrap()
    });
    if let Some(c) = TO.captures(s).filter(|c| c.name("unit").is_some() || c.name("step").is_some() && matches!(&c["to"], "to" | "auf")) {
        let device = target(&c["name"], explicit).filter(|name| LAMP.is_match(name) && !name.split(' ').any(|w| matches!(w, "to" | "me" | "when" | "whenever")))?;
        return Some(json!({"action":"brightness","target":device,"percent":c["n"].parse::<u64>().ok()?}));
    }
    let (rest, by) = match AMOUNT.captures(s) {
        Some(c) => (AMOUNT.replace(s, "$4").trim_end().to_string(), if c.name("bit").is_some() { 15 } else if c.name("lot").is_some() { 50 } else { c["n"].parse().ok()? }),
        None => (s.to_string(), 30),
    };
    let c = STEP.captures(&rest)?;
    let name = c.name("a").or(c.name("b"))?.as_str();
    let device = target(name, explicit).or_else(|| ROOM.is_match(article(name)).then(|| format!("{} lights", article(name))))?;
    let up = c.name("a_up").or(c.name("b_up")).is_some();
    (explicit || LAMP.is_match(&device)).then(|| json!({"action":"brightness","target":device,"by":if up { by } else { -by }}))
}

/// "Hallo, ich möchte das Licht im Flur ausschalten": what is said around it is no name.
fn bare(s: &str) -> &str {
    static AROUND: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:hallo|hello|hey|hi|bitte|please|mal|doch|jetzt|now|give me|ich (?:möchte|will|würde gerne?)|i (?:want|would like|need)(?: you)? to|(?:kannst|könntest|würdest) du|(?:can|could|would) you) )+").unwrap()
    });
    let s = s.trim();
    AROUND.find(s).map_or(s, |around| &s[around.end()..])
}

/// "Lights in the kitchen" and "kitchen lights" address the same selection.
/// A custom name without a device noun needs the explicit "smart home" prefix.
fn target(raw: &str, explicit: bool) -> Option<String> {
    let raw = article(bare(raw));
    // ("The brightness of the lamp".)
    let raw = ["brightness of ", "helligkeit von ", "helligkeit vom ", "helligkeit "].into_iter().find_map(|of| raw.strip_prefix(of)).map_or(raw, article);
    // (Nor is a time one: "um neun Uhr das Licht ausschalten" is not for now.)
    // ("The light I'm pointing at" is no name either.)
    if raw.is_empty()
        || crate::intents::speaks_of_himself(raw)
        || raw.split(' ').any(|w| matches!(w, "you" | "youre" | "du" | "uhr" | "oclock" | "minutes" | "minuten" | "hours" | "stunden" | "and" | "und" | "or" | "oder" | "then" | "dann" | "if" | "wenn" | "not" | "nicht" | "dont" | "never" | "kein" | "keine" | "except" | "but" | "außer"))
    {
        return None;
    }
    let (room, noun) = [" in der ", " in dem ", " in ", " im ", " auf der ", " auf dem ", " am ", " on the "].into_iter().find_map(|in_room| raw.split_once(in_room)).map_or(("", raw), |(noun, room)| (article(room), noun));
    if !explicit {
        if ["edge light", "randlicht", "night light", "nightlight", "nachtlicht", "night mode", "keyboard", "tastatur", "monitor", "screen", "gpu", "cpu", "processor", "prozessor", "graphics card", "grafikkarte", "case fan", "pc fan", "flashlight"]
            .iter()
            .any(|w| raw.contains(w))
        {
            return None;
        }
        // ("The temperature in Berlin" is the weather's; one in a room of his is a sensor's.)
        const ROOMS: &[&str] = &["room", "kitchen", "bath", "office", "hall", "garage", "basement", "attic", "cellar", "garden", "house", "flat", "zimmer", "küche", "bad", "büro", "keller", "flur", "garten", "haus", "wohnung"];
        if !room.is_empty() && ["temperature", "temperatur", "humidity", "luftfeuchtigkeit"].iter().any(|w| noun.ends_with(w)) && !ROOMS.iter().any(|w| room.contains(w)) {
            return None;
        }
        static DEVICE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
            r"(?:\b(?:lights?|lamps?|(?:led |light )?strip|plugs?|switch(?:es)?|sockets?|outlets?|fans?|thermostat|blinds?|curtains?|sensors?|temperature|humidity)|licht(?:er)?|lampen?|steckdose|stecker|beleuchtung|schalter|ventilator|heizung|rollos?|rolll?aden|jalousien?|sensor|temperatur|luftfeuchtigkeit)$"
        ).unwrap()
        });
        if !DEVICE.is_match(noun) {
            return None;
        }
    }
    Some(if room.is_empty() { raw.into() } else { format!("{room} {noun}") })
}

/// The kit passes normalized English or German. Keep instructions, questions
/// and unrelated PC settings distinct even before a hub is configured.
pub fn command(s: &str) -> Option<Value> {
    let s = bare(s.strip_prefix("jay ").unwrap_or(s));
    static HUB: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^(?:open |show |configure |set up |connect (?:to )?|öffne |oeffne |zeig(?:e)? (?:mir )?|verbinde (?:dich mit )?)?(?:the |my |mein |das )?(?:smart[ -]?home|home ?assistant)(?: (?:setup|settings|einstellungen|einrichten))?$"
    ).unwrap()
    });
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:list|show(?: me)?|what are|zeig(?:e)?(?: mir)?)(?: all)?(?: my| the| meine| die)? (?:smart[ -]?home|home ?assistant|smart)[ -]?(?:devices|geräte|geraete)$",
        )
        .unwrap()
    });
    if HUB.is_match(s) {
        return Some(json!({"action":"setup"}));
    }
    if LIST.is_match(s) {
        return Some(json!({"action":"list"}));
    }
    let prefixed = ["smart home ", "smarthome ", "smart-home ", "home assistant "].into_iter().find_map(|h| s.strip_prefix(h));
    let (s, explicit) = (prefixed.unwrap_or(s), prefixed.is_some());
    if let Some(step) = dimmed(s, explicit) {
        return Some(step);
    }
    let (verb, rest) = s.split_once(' ')?;

    let lights = |action: &str, name: &str| (matches!(action, "on" | "off") && ROOM.is_match(article(name))).then(|| format!("{} lights", article(name)));
    let call = |action: &str, name: &str| Some(json!({"action":action,"target":target(name, explicit).or_else(|| lights(action, name))?}));
    let power = |value: &str| match value {
        "on" | "an" | "ein" => Some("on"),
        "off" | "aus" => Some("off"),
        _ => None,
    };
    match verb {
        "is" | "are" | "ist" | "sind" | "check" | "read" | "lies" | "prüfe" | "whats" | "what" | "wie" | "was" => {
            let rest = ["is ", "ist ", "the status of ", "the state of "].into_iter().fold(rest, |s, p| s.strip_prefix(p).unwrap_or(s));
            // "What is the speed of light", "what color is the light", "what is a fan", "what is light": knowledge, no lamp of his.
            // ("What about the lights?" says nothing of what is to become of them.)
            let asks_what = matches!(verb, "whats" | "what" | "was" | "wie") && (!rest.contains(' ') || ["a ", "an ", "ein ", "eine ", "about ", "ist mit ", "if "].iter().any(|a| rest.starts_with(a)));
            if !explicit && (asks_what || rest.split(' ').any(|w| matches!(w, "of" | "is" | "are" | "von" | "ist" | "sind"))) {
                return None;
            }
            if !explicit && matches!(article(rest), "temperature" | "humidity" | "temperatur" | "luftfeuchtigkeit") {
                return None;
            }
            // ("Wie ist draußen die Temperatur" is the weather's.)
            if !explicit && rest.split(' ').any(|w| matches!(w, "outside" | "outdoors" | "draußen" | "draussen")) && ["temperature", "temperatur", "humidity", "luftfeuchtigkeit"].iter().any(|what| rest.contains(what)) {
                return None;
            }
            let name = rest.rsplit_once(' ').filter(|(_, v)| power(v).is_some() || matches!(*v, "open" | "closed" | "auf" | "zu")).map_or(rest, |(n, _)| n);
            if !explicit && matches!(article(name), "lights" | "lamps" | "lichter" | "lampen") {
                return call("status", "all lights");
            }
            return call("status", name);
        }
        "turn" | "switch" | "put" | "schalt" | "schalte" | "mach" | "mache" | "blende" => {
            // "Switch the lights off in the bedroom". (Not "in ten minutes".)
            for (state, action) in [(" off in ", "off"), (" on in ", "on"), (" aus im ", "off"), (" an im ", "on"), (" aus in ", "off"), (" an in ", "on")] {
                if let Some((name, room)) = rest.split_once(state).filter(|(_, room)| !["minute", "hour", "second", "stunde", "sekunde"].iter().any(|time| room.contains(time))) {
                    return call(action, &format!("{} {}", article(room), article(name)));
                }
            }
            if let Some((state, name)) = rest.split_once(' ') {
                if let Some(action) = power(state) {
                    return call(action, name);
                }
            }
            if let Some((name, state)) = rest.rsplit_once(' ') {
                if let Some(action) = power(state) {
                    return call(action, name);
                }
                if matches!(state, "auf" | "zu") {
                    return call(if state == "auf" { "open" } else { "close" }, name);
                }
            }
        }
        "open" | "close" | "stop" | "öffne" | "oeffne" | "schließe" | "schliesse" | "stoppe" => {
            // (What has a switch and no leaf is switched: "aktiviere das Licht" is read as "öffne".)
            if SWITCHED.is_match(rest) {
                return call(if matches!(verb, "open" | "öffne" | "oeffne") { "on" } else { "off" }, rest);
            }
            return call(
                match verb {
                    "open" | "öffne" | "oeffne" => "open",
                    "stop" | "stoppe" => "stop",
                    _ => "close",
                },
                rest,
            );
        }
        "activate" | "run" | "aktiviere" | "starte" => {
            let name = article(rest);
            if SWITCHED.is_match(rest) || ROOM.is_match(name) {
                return call("on", rest);
            }
            let scene = name.strip_prefix("scene ").or_else(|| name.strip_prefix("szene ")).or_else(|| name.strip_suffix(" scene")).or_else(|| name.strip_suffix(" szene"))?;
            return Some(json!({"action":"activate","target":target(scene, true)?}));
        }
        "deactivate" | "disable" | "deaktiviere" => return call("off", rest),
        "set" | "make" | "dim" | "dimm" | "dimme" | "stell" | "stelle" | "setz" | "setze" => {}
        _ if !matches!(verb, "i" | "he" | "she" | "it" | "they" | "we" | "you" | "keep" | "leave" | "let" | "lets" | "did" | "should" | "why" | "how" | "ich" | "wir" | "lass") => {

            let (name, state) = s.rsplit_once(' ')?;
            if name.split_whitespace().count() > 4 || name.split_whitespace().any(|w| matches!(w, "is" | "are" | "was" | "ist" | "sind" | "turn" | "switch" | "keep" | "leave")) {
                return None;
            }
            if matches!(state, "brighter" | "darker" | "dimmer" | "heller" | "dunkler") {
                return dimmed(&format!("make {s}"), explicit);
            }
            // ("Esszimmer ausschalten".)
            let state = match state {
                "einschalten" | "anschalten" | "anmachen" => "on",
                "ausschalten" | "abschalten" | "ausmachen" => "off",
                _ => state,
            };
            return call(power(state)?, name);
        }
        _ => return None,
    }
    let (name, value) = rest.rsplit_once(" to ").or_else(|| rest.rsplit_once(" auf ")).or_else(|| rest.rsplit_once(' '))?;
    let device = target(name.strip_suffix(" speed").unwrap_or(name), explicit)?;
    if crate::interface::parse_color(value).is_some() {
        return Some(json!({"action":"color","target":device,"color":value}));
    }
    if device.ends_with("thermostat") || device.ends_with("heizung") {
        let value = value.strip_suffix(" degrees").or_else(|| value.strip_suffix(" grad")).unwrap_or(value);
        let degrees = value.parse::<f64>().ok().filter(|n| n.is_finite()).or_else(|| crate::intents::spoken_level(value).map(|n| n as f64))?;
        return Some(json!({"action":"temperature","target":device,"degrees":degrees}));
    }
    let value = value.strip_suffix('%').or_else(|| value.strip_suffix(" percent")).or_else(|| value.strip_suffix(" prozent")).unwrap_or(value).trim();
    let level = match article(value).trim_start_matches("a ") {
        "one hundred" | "einhundert" | "full" | "full brightness" | "maximum" | "max" => 100,
        "minimum" | "min" => 1,
        _ => value.parse::<u64>().ok().or_else(|| crate::intents::spoken_level(value))?,
    };
    let action = if device.ends_with("fan") || device.ends_with("ventilator") { "speed" } else { "brightness" };
    Some(json!({"action":action,"target":device,"percent":level}))
}

#[cfg(test)]
#[path = "smart_home_tests.rs"]
mod tests;
