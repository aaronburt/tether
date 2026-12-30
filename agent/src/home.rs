use serde_json::{Value, json};
use tether_core::{
    CallEntry, DndState, FindState, LocationFix, Notification, PhoneStatus, PowerState,
};

pub const DISCOVERY: &str = "homeassistant";
const UNKNOWN: &str = "None";
const AGENT_TOPIC: &str = "tether/agent";
pub const LOCATION_MINUTES: std::ops::RangeInclusive<u32> = 1..=1440;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publish {
    pub topic: String,
    pub payload: String,
    pub retain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Ring(bool),
    Locate,
    AutoLocate(bool),
    LocationMinutes(u32),
    Dnd(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    id: String,
}

fn state(topic: String, payload: impl Into<String>) -> Publish {
    Publish {
        topic,
        payload: payload.into(),
        retain: true,
    }
}

fn moment(topic: String, payload: Value) -> Publish {
    Publish {
        topic,
        payload: payload.to_string(),
        retain: false,
    }
}

fn online(available: bool) -> &'static str {
    if available { "online" } else { "offline" }
}

fn on(value: bool) -> &'static str {
    if value { "ON" } else { "OFF" }
}

impl Device {
    pub fn new(channel: &[u8]) -> Self {
        Self {
            id: channel
                .iter()
                .take(6)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        }
    }

    pub fn identifier(&self) -> String {
        format!("tether_{}", self.id)
    }

    fn topic(&self, rest: &str) -> String {
        format!("tether/{}/{rest}", self.id)
    }

    fn discovery_topic(&self) -> String {
        format!("{DISCOVERY}/device/tether_{}/config", self.id)
    }

    pub fn commands(&self) -> String {
        self.topic("+/set")
    }

    pub fn command(&self, topic: &str, payload: &[u8]) -> Option<Command> {
        match (
            topic.strip_prefix(&self.topic(""))?,
            std::str::from_utf8(payload).ok()?,
        ) {
            ("ring/set", "start") => Some(Command::Ring(true)),
            ("ring/set", "stop") => Some(Command::Ring(false)),
            ("location/set", "locate") => Some(Command::Locate),
            ("auto_location/set", "ON") => Some(Command::AutoLocate(true)),
            ("auto_location/set", "OFF") => Some(Command::AutoLocate(false)),
            ("location_interval/set", minutes) => minutes
                .parse()
                .ok()
                .filter(|minutes| LOCATION_MINUTES.contains(minutes))
                .map(Command::LocationMinutes),
            ("dnd/set", "ON") => Some(Command::Dnd(true)),
            ("dnd/set", "OFF") => Some(Command::Dnd(false)),
            _ => None,
        }
    }

    fn component(
        &self,
        platform: &str,
        key: &str,
        name: &str,
        needs: &[&str],
        extra: Value,
    ) -> Value {
        let mut availability = vec![json!({ "topic": AGENT_TOPIC })];
        availability.extend(
            needs
                .iter()
                .map(|need| json!({ "topic": self.topic(need) })),
        );
        let mut component = json!({
            "p": platform,
            "name": name,
            "unique_id": format!("tether_{}_{key}", self.id),
            "availability": availability,
            "availability_mode": "all",
        });
        if let (Some(component), Value::Object(extra)) = (component.as_object_mut(), extra) {
            component.extend(extra);
        }
        component
    }

    pub fn discovery(&self) -> Publish {
        let components = json!({
            "notification": self.component("event", "notification", "Notification", &[], json!({
                "state_topic": self.topic("notification"),
                "event_types": ["posted", "removed"],
            })),
            "call": self.component("event", "call", "Call", &[], json!({
                "state_topic": self.topic("call"),
                "event_types": ["incoming", "outgoing", "missed", "rejected", "blocked", "voicemail", "other"],
            })),
            "connected": self.component("binary_sensor", "connected", "Connected", &[], json!({
                "device_class": "connectivity",
                "state_topic": self.topic("phone"),
                "payload_on": "online",
                "payload_off": "offline",
            })),
            "battery": self.component("sensor", "battery", "Battery", &[], json!({
                "device_class": "battery",
                "state_class": "measurement",
                "unit_of_measurement": "%",
                "state_topic": self.topic("battery/level"),
            })),
            "charging": self.component("binary_sensor", "charging", "Charging", &[], json!({
                "device_class": "battery_charging",
                "state_topic": self.topic("battery/charging"),
            })),
            "ring": { "p": "button" },
            "stop": { "p": "button" },
            "ringer": self.component("switch", "ringer", "Ring phone", &["phone", "ring/available"], json!({
                "state_topic": self.topic("ring/state"),
                "command_topic": self.topic("ring/set"),
                "payload_on": "start",
                "payload_off": "stop",
                "state_on": "ON",
                "state_off": "OFF",
                "icon": "mdi:phone-ring",
            })),
            "ringing": self.component("binary_sensor", "ringing", "Ringing", &["phone", "ring/available"], json!({
                "state_topic": self.topic("ring/state"),
            })),
            "locate": self.component("button", "locate", "Locate", &["phone", "location/available"], json!({
                "command_topic": self.topic("location/set"),
                "payload_press": "locate",
            })),
            "location": self.component("device_tracker", "location", "Location", &[], json!({
                "json_attributes_topic": self.topic("location"),
                "source_type": "gps",
            })),
            "auto_location": self.component("switch", "auto_location", "Auto pull location", &[], json!({
                "state_topic": self.topic("auto_location/state"),
                "command_topic": self.topic("auto_location/set"),
                "icon": "mdi:map-marker-radius",
            })),
            "location_interval": self.component("number", "location_interval", "Location interval", &[], json!({
                "state_topic": self.topic("location_interval/state"),
                "command_topic": self.topic("location_interval/set"),
                "min": LOCATION_MINUTES.start(),
                "max": LOCATION_MINUTES.end(),
                "step": 1,
                "mode": "box",
                "unit_of_measurement": "min",
                "icon": "mdi:timer-outline",
            })),
            "dnd": self.component("switch", "dnd", "Do not disturb", &["phone", "dnd/available"], json!({
                "state_topic": self.topic("dnd/state"),
                "command_topic": self.topic("dnd/set"),
            })),
        });
        let config = json!({
            "dev": {
                "identifiers": [self.identifier()],
                "name": "Tether phone",
                "manufacturer": "Tether",
            },
            "o": { "name": "Tether", "sw_version": env!("CARGO_PKG_VERSION") },
            "cmps": components,
        });
        state(self.discovery_topic(), config.to_string())
    }

    pub fn removal(&self) -> Publish {
        state(self.discovery_topic(), "")
    }

    pub fn agent(running: bool) -> Publish {
        state(AGENT_TOPIC.into(), online(running))
    }

    pub fn phone(&self, connected: bool) -> Publish {
        state(self.topic("phone"), online(connected))
    }

    pub fn battery(&self, status: &PhoneStatus) -> [Publish; 2] {
        let level = status
            .battery
            .map_or_else(|| UNKNOWN.into(), |level| level.to_string());
        let charging = match status.power {
            PowerState::Charging | PowerState::Full => on(true),
            PowerState::OnBattery | PowerState::NotCharging => on(false),
            PowerState::Unknown => UNKNOWN,
        };
        [
            state(self.topic("battery/level"), level),
            state(self.topic("battery/charging"), charging),
        ]
    }

    pub fn find(&self, find: FindState) -> [Publish; 3] {
        [
            state(self.topic("ring/available"), online(find.ring)),
            state(self.topic("ring/state"), on(find.ringing)),
            state(self.topic("location/available"), online(find.location)),
        ]
    }

    pub fn dnd(&self, dnd: DndState) -> [Publish; 2] {
        [
            state(self.topic("dnd/available"), online(dnd.available)),
            state(self.topic("dnd/state"), on(dnd.on)),
        ]
    }

    pub fn auto_location(&self, pulling: bool, minutes: u32) -> [Publish; 2] {
        [
            state(self.topic("auto_location/state"), on(pulling)),
            state(self.topic("location_interval/state"), minutes.to_string()),
        ]
    }

    pub fn location(&self, fix: LocationFix) -> Publish {
        moment(
            self.topic("location"),
            json!({
                "latitude": f64::from(fix.latitude_e7) / 1e7,
                "longitude": f64::from(fix.longitude_e7) / 1e7,
                "gps_accuracy": fix.accuracy,
                "time": fix.time,
            }),
        )
    }

    pub fn posted(&self, notification: &Notification) -> Publish {
        moment(
            self.topic("notification"),
            json!({
                "event_type": "posted",
                "key": notification.key,
                "app": notification.app,
                "title": notification.title,
                "text": notification.text,
                "time": notification.time,
            }),
        )
    }

    pub fn removed(&self, key: &str) -> Publish {
        moment(
            self.topic("notification"),
            json!({ "event_type": "removed", "key": key }),
        )
    }

    pub fn call(&self, call: &CallEntry) -> Publish {
        moment(
            self.topic("call"),
            json!({
                "event_type": call.kind,
                "number": call.number,
                "name": call.name,
                "time": call.time,
                "duration": call.duration,
            }),
        )
    }
}
