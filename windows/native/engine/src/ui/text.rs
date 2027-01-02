use base64::{Engine, engine::general_purpose::STANDARD};
use tether_core::{CallKind, FileResult, PhoneNetwork, PowerState, ScreenStatus};

use crate::{
    CallView, Closed, DirectView, FindView, Reach, SyncStatus, View,
    files::{FileStatus, FileView},
    photos::PhotoStatus,
    sharing::TextStatus,
    ui::clock::when,
};

pub fn status(link: &str) -> &'static str {
    match link {
        "waiting" => "Waiting for phone",
        "secured" => "Connected",
        "offline" => "Offline",
        "refused" => "Refused",
        _ => "Connecting",
    }
}

pub fn detail(view: &View) -> String {
    match view.link {
        "secured" => "End-to-end encrypted".into(),
        "waiting" if view.paired => "Your phone isn't connected".into(),
        "waiting" => "No phone paired yet".into(),
        "connecting" if view.direct.is_some() => "Getting ready".into(),
        "connecting" => "Reaching your relay".into(),
        _ => view.detail.clone(),
    }
}

pub fn relay(link: &str) -> &'static str {
    match link {
        "secured" | "waiting" => "Connected to your relay",
        "connecting" => "Connecting to your relay",
        "refused" => "Your relay refused this PC",
        _ => "Can't reach your relay",
    }
}

pub fn reach(direct: &DirectView) -> (&'static str, String, bool) {
    let port = direct.port;
    match direct.reach {
        Reach::Opening => (
            "Asking your router to open a port",
            "This takes a few seconds.".into(),
            false,
        ),
        Reach::Everywhere => (
            "Your router opened the way in",
            format!("Port {port} leads to this PC while Tether is open. Try it with Wi-Fi off on your phone: only that shows whether it works away from home."),
            false,
        ),
        Reach::HomeOnly(Closed::NoNetwork) => (
            "This PC has no network",
            "Your phone can't connect until this PC is back on your network.".into(),
            true,
        ),
        Reach::HomeOnly(reason) => (
            "Only works at home",
            match reason {
                Closed::NoRouter => "Your router didn't answer. Turn on UPnP in its settings to connect from outside your home. Tether keeps asking.".into(),
                Closed::PortTaken => format!("Your router already uses port {port} for something else."),
                Closed::NotPublic(address) => format!("Your router's own address, {address}, isn't public. Another router or your internet provider stands in between, so nothing outside your home can reach this PC."),
                _ => format!("Your router refused to open port {port}."),
            },
            true,
        ),
    }
}

pub fn addresses(direct: &DirectView) -> String {
    let addresses: Vec<String> = direct.addresses.iter().map(ToString::to_string).collect();
    if addresses.is_empty() {
        "No address yet".into()
    } else {
        addresses.join(", ")
    }
}

pub const MOVED: &str = "Your phone doesn't know all of this PC's addresses. Unpair, then scan the new code to use them.";

pub fn power(power: PowerState) -> &'static str {
    match power {
        PowerState::Charging => "Charging",
        PowerState::Full => "Full",
        PowerState::OnBattery => "On battery",
        PowerState::NotCharging => "Not charging",
        PowerState::Unknown => "Unknown",
    }
}

pub fn network(network: PhoneNetwork) -> &'static str {
    match network {
        PhoneNetwork::Wifi => "Wi-Fi",
        PhoneNetwork::Mobile => "Mobile",
        PhoneNetwork::Ethernet => "Ethernet",
        PhoneNetwork::Vpn => "VPN",
        PhoneNetwork::Other => "Other",
        PhoneNetwork::Unknown => "Unknown",
    }
}

pub fn call(kind: CallKind) -> &'static str {
    match kind {
        CallKind::Incoming => "Incoming",
        CallKind::Outgoing => "Outgoing",
        CallKind::Missed => "Missed",
        CallKind::Rejected => "Rejected",
        CallKind::Blocked => "Blocked",
        CallKind::Voicemail => "Voicemail",
        CallKind::Other => "Other",
    }
}

pub fn caller(call: &CallView) -> String {
    [&call.name, &call.number]
        .into_iter()
        .find(|text| !text.is_empty())
        .cloned()
        .unwrap_or_else(|| "Unknown number".into())
}

pub fn duration(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    match (hours, minutes, seconds) {
        (0, 0, 0) => String::new(),
        (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
        (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

pub fn latency(milliseconds: Option<u64>) -> String {
    match milliseconds {
        None => "—".into(),
        Some(0) => "<1 ms".into(),
        Some(milliseconds) => format!("{milliseconds} ms"),
    }
}

pub fn sync_trouble(view: &View) -> Option<(&'static str, bool)> {
    if view.link != "secured" {
        return None;
    }
    match view.sync {
        SyncStatus::Syncing | SyncStatus::Synced => None,
        SyncStatus::Unsupported => Some(("Update phone app to sync", false)),
        SyncStatus::Unavailable => Some(("Check phone notification access", true)),
        SyncStatus::TimedOut => Some(("Sync timed out", true)),
    }
}

pub fn can_refresh(view: &View) -> bool {
    view.link == "secured" && !matches!(view.sync, SyncStatus::Syncing | SyncStatus::Unsupported)
}

pub fn access(view: &View) -> (&'static str, bool) {
    if view.link != "secured" {
        return ("Connect your phone to check access.", false);
    }
    match view.sync {
        SyncStatus::Syncing => ("Checking notification access…", false),
        SyncStatus::Synced => ("Notification access confirmed at last sync.", false),
        SyncStatus::Unavailable => (
            "Open Tether on your phone and check notification access.",
            true,
        ),
        SyncStatus::TimedOut => (
            "Your phone didn't respond. Try refreshing notifications.",
            true,
        ),
        SyncStatus::Unsupported => (
            "Update Tether on your phone to check notification access.",
            false,
        ),
    }
}

pub fn unavailable(view: &View) -> String {
    let missing: Vec<&str> = [
        (view.find.can_locate, "location"),
        (view.dnd.available, "Do not disturb"),
        (view.incoming.available, "call control"),
        (view.screen.allowed, "screen sharing"),
    ]
    .into_iter()
    .filter_map(|(available, name)| (!available).then_some(name))
    .collect();
    if view.link != "secured" || missing.is_empty() {
        String::new()
    } else {
        format!("Off or unavailable on your phone — {}.", missing.join(", "))
    }
}

pub fn dnd(view: &View) -> &'static str {
    let dnd = &view.dnd;
    if view.link != "secured" {
        "Connect your phone to control Do not disturb."
    } else if !dnd.available {
        "Turn on Do not disturb access on your phone"
    } else if dnd.on && !dnd.can_turn_off {
        "Turned on on your phone. It can't be turned off from here."
    } else if dnd.on {
        "Your phone is in Do not disturb."
    } else {
        "Turns on Do not disturb on your phone."
    }
}

pub fn clipboard(view: &View) -> &'static str {
    let clipboard = &view.clipboard;
    if !view.preferences.clipboard {
        "Copy text on your phone or this PC and paste it on the other."
    } else if view.link != "secured" {
        "Connect your phone to sync the clipboard."
    } else if !clipboard.available {
        "Update Tether on your phone to sync the clipboard."
    } else {
        match (clipboard.phone_receives, clipboard.phone_sends) {
            (true, true) => "On, both ways.",
            (true, false) => {
                "On from this PC to your phone. For the other way, turn on Share clipboard under Dangerous on your phone."
            }
            (false, true) => {
                "On from your phone to this PC. For the other way, turn on Receive clipboard on your phone."
            }
            (false, false) => "Turn on Receive clipboard on your phone.",
        }
    }
}

pub fn phone_summary(view: &View) -> String {
    let connection = format!("{} · {}", status(view.link), detail(view));
    let Some(phone) = view
        .phone_status
        .as_ref()
        .filter(|_| view.link == "secured")
    else {
        return connection;
    };
    let level = phone
        .battery
        .map_or_else(|| "Battery unknown".into(), |level| format!("{level}%"));
    let power = match phone.power {
        PowerState::Unknown => "Power unknown",
        known => power(known),
    };
    let network = match phone.network {
        PhoneNetwork::Unknown => "Network unknown",
        known => network(known),
    };
    [phone.name.as_str(), &connection, &level, power, network].join(" · ")
}

pub fn find(find: &FindView, linked: bool, now: i64) -> (&'static str, String) {
    let title = if find.fix.is_some() {
        "Your phone's last location"
    } else {
        "No location yet"
    };
    let shown = find.fix.map(|fix| when(fix.time, now));
    let text = if find.locating {
        "Asking your phone…".into()
    } else if find.location_failed {
        let showing = shown.map_or_else(String::new, |time| format!(" Showing {time}."));
        format!("Your phone couldn't get its location.{showing}")
    } else if let Some((fix, time)) = find.fix.zip(shown) {
        format!("{time}, within {} m.", fix.accuracy)
    } else if !linked {
        "Connect your phone to find it.".into()
    } else if !find.can_locate {
        "Turn on Share location on your phone to see it on the map.".into()
    } else {
        "Your phone only sends its location when you ask.".into()
    };
    (title, text)
}

pub fn ring(find: &FindView, linked: bool) -> &'static str {
    if find.ringing {
        "Ringing. It stops by itself after a minute."
    } else if linked && !find.can_ring {
        "Turn on Ring this phone on your phone to ring it from here."
    } else {
        ""
    }
}

pub fn shared(status: TextStatus) -> &'static str {
    match status {
        TextStatus::Received => "From your phone",
        TextStatus::Sending => "Sending…",
        TextStatus::Delivered => "Sent to your phone",
        TextStatus::Failed => "Not confirmed by your phone",
    }
}

pub fn share_hint(view: &View) -> &'static str {
    let known = view.sharing.available || view.files.available;
    match (can_share(view), can_send_files(view)) {
        _ if view.link != "secured" => "Connect your phone to send to it.",
        _ if !known => "Update Tether on your phone to send to it.",
        (true, true) => "Ctrl+Enter sends. You can also drop files here.",
        (true, false) if !view.files.available => {
            "Ctrl+Enter sends. Update Tether on your phone to send files."
        }
        (true, false) => "Ctrl+Enter sends. Turn on Receive files on your phone to send files.",
        (false, true) => "Drop files here, or turn on Receive links and text on your phone.",
        (false, false) => "Turn on Receive links and text or Receive files on your phone.",
    }
}

pub fn can_send_files(view: &View) -> bool {
    view.link == "secured" && view.files.available && view.files.receive
}

pub fn bytes(count: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if count < 1000 {
        return format!("{count} bytes");
    }
    let mut amount = count as f64;
    let mut unit = "";
    for next in UNITS {
        if amount < 999.5 {
            break;
        }
        amount /= 1000.0;
        unit = next;
    }
    if amount < 9.95 {
        format!("{amount:.1} {unit}")
    } else {
        format!("{amount:.0} {unit}")
    }
}

pub fn file_progress(file: &FileView) -> String {
    if file.status == FileStatus::Moving && file.done < file.size {
        format!("{} of {}", bytes(file.done), bytes(file.size))
    } else if file.size > 0 {
        bytes(file.size)
    } else {
        String::new()
    }
}

pub fn file(file: &FileView, linked: bool) -> &'static str {
    match (file.status, file.incoming) {
        (FileStatus::Waiting | FileStatus::Moving, _) if !linked => "Waiting for your phone",
        (FileStatus::Waiting, _) => "Waiting",
        (FileStatus::Moving, true) => "Receiving",
        (FileStatus::Moving, false) => "Sending",
        (FileStatus::Ended(FileResult::Saved), true) => "Saved in Downloads",
        (FileStatus::Ended(FileResult::Saved), false) => "Saved on your phone",
        (FileStatus::Ended(FileResult::Off), _) => "Receive files is off on your phone",
        (FileStatus::Ended(FileResult::NoSpace), true) => "This PC is out of space",
        (FileStatus::Ended(FileResult::NoSpace), false) => "Your phone is out of space",
        (FileStatus::Ended(FileResult::Cancelled), _) => "Cancelled",
        (FileStatus::Ended(FileResult::Failed), true) => "Could not be received",
        (FileStatus::Ended(FileResult::Failed), false) => "Could not be sent",
    }
}

pub fn can_share(view: &View) -> bool {
    view.link == "secured" && view.sharing.available && view.sharing.receive
}

pub fn photos(
    view: &View,
    status: &PhotoStatus,
    any: bool,
) -> Option<(&'static str, &'static str)> {
    if view.preferences.privacy {
        Some(("Photos are hidden", "Turn off privacy mode to see them."))
    } else if !status.connected || view.link != "secured" {
        Some((
            "Phone not connected",
            "Connect your phone to see its recent photos.",
        ))
    } else if !status.available {
        Some((
            "Photo sharing is off",
            "Turn on Share recent photos in Tether on your phone.",
        ))
    } else if any {
        None
    } else if status.failed {
        Some(("Your phone didn't respond", "Try refreshing."))
    } else if status.loading || status.stale {
        Some(("Loading photos", ""))
    } else {
        Some(("No photos", "There are no pictures on your phone to show."))
    }
}

pub fn screen(view: &View) -> (&'static str, &'static str) {
    let screen = &view.screen;
    if view.link != "secured" {
        ("Phone screen", "Connect your phone to share its screen.")
    } else if !screen.available {
        (
            "Phone screen",
            "Update Tether on your phone to share its screen.",
        )
    } else if !screen.allowed {
        (
            "Phone screen",
            "Turn on Allow screen sharing on your phone.",
        )
    } else {
        match screen.status {
            ScreenStatus::WaitingApproval => (
                "Approve on your phone",
                "Tap Share on the notification to start streaming.",
            ),
            ScreenStatus::Denied => (
                "Request declined",
                "Screen sharing was declined on your phone. Try again when ready.",
            ),
            ScreenStatus::Unavailable => (
                "Screen unavailable",
                "Another desktop may already be watching, or capture isn't available.",
            ),
            ScreenStatus::Live => (
                "Starting stream…",
                "Waiting for the first frame from your phone.",
            ),
            _ => (
                "Phone screen",
                "Click Start to ask your phone to share its screen for this session.",
            ),
        }
    }
}

pub fn artwork(encoded: Option<&str>) -> Option<Vec<u8>> {
    STANDARD.decode(encoded?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_latency_read_like_a_clock() {
        assert_eq!(duration(0), "");
        assert_eq!(duration(9), "0:09");
        assert_eq!(duration(754), "12:34");
        assert_eq!(duration(3661), "1:01:01");
        assert_eq!(latency(None), "—");
        assert_eq!(latency(Some(0)), "<1 ms");
        assert_eq!(latency(Some(42)), "42 ms");
    }

    #[test]
    fn an_unusable_relay_explains_itself_and_everything_waits_for_the_phone() {
        let mut view = View::empty();
        view.link = "offline";
        view.detail = "no route".into();
        assert_eq!(detail(&view), "no route");
        assert_eq!(relay("offline"), "Can't reach your relay");
        assert!(!can_refresh(&view) && !can_share(&view));
        assert_eq!(unavailable(&view), "");
        assert_eq!(sync_trouble(&view), None);
        assert_eq!(screen(&view).1, "Connect your phone to share its screen.");
        view.link = "secured";
        view.sync = SyncStatus::TimedOut;
        assert!(can_refresh(&view));
        assert_eq!(sync_trouble(&view), Some(("Sync timed out", true)));
        view.sync = SyncStatus::Synced;
        view.last_sync = Some(1);
        assert_eq!(sync_trouble(&view), None);
        assert!(unavailable(&view).starts_with("Off or unavailable on your phone — location, "));
    }

    #[test]
    fn a_pc_that_only_works_at_home_says_so_and_why() {
        let mut direct = DirectView {
            port: 30_001,
            reach: Reach::Opening,
            addresses: Vec::new(),
            moved: false,
        };
        assert_eq!(addresses(&direct), "No address yet");
        assert!(!reach(&direct).2);
        direct.addresses = vec!["192.168.1.20:30001".parse().unwrap()];
        for (closed, word) in [
            (Closed::NoRouter, "UPnP"),
            (Closed::Refused, "refused to open port 30001"),
            (Closed::PortTaken, "already uses port 30001"),
            (Closed::NotPublic([100, 64, 0, 1].into()), "100.64.0.1"),
        ] {
            direct.reach = Reach::HomeOnly(closed);
            let (heading, reason, warn) = reach(&direct);
            assert!(warn && reason.contains(word), "{reason}");
            assert_eq!(heading, "Only works at home");
        }
        direct.reach = Reach::HomeOnly(Closed::NoNetwork);
        assert_eq!(reach(&direct).0, "This PC has no network");
        direct.reach = Reach::Everywhere;
        direct.addresses.push("203.0.113.9:30001".parse().unwrap());
        assert!(!reach(&direct).2);
        assert_eq!(addresses(&direct), "192.168.1.20:30001, 203.0.113.9:30001");
    }

    #[test]
    fn clipboard_sync_names_what_is_missing() {
        let mut view = View::empty();
        assert!(clipboard(&view).starts_with("Copy text"));
        view.preferences.clipboard = true;
        assert!(clipboard(&view).starts_with("Connect your phone"));
        view.link = "secured";
        assert!(clipboard(&view).starts_with("Update Tether"));
        view.clipboard.available = true;
        assert_eq!(clipboard(&view), "Turn on Receive clipboard on your phone.");
        view.clipboard.phone_receives = true;
        assert!(clipboard(&view).contains("Share clipboard under Dangerous"));
        view.clipboard.phone_sends = true;
        assert_eq!(clipboard(&view), "On, both ways.");
        view.clipboard.phone_receives = false;
        assert!(clipboard(&view).ends_with("turn on Receive clipboard on your phone."));
    }

    #[test]
    fn sizes_are_short() {
        for (count, text) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (1000, "1.0 KB"),
            (45_300, "45 KB"),
            (999_600, "1.0 MB"),
            (2_640_000, "2.6 MB"),
            (68_719_476_736, "69 GB"),
        ] {
            assert_eq!(bytes(count), text);
        }
    }

    #[test]
    fn the_hint_names_the_switch_that_is_missing() {
        let mut view = View::empty();
        view.link = "secured";
        assert!(share_hint(&view).starts_with("Update Tether"));
        view.sharing.available = true;
        view.files.available = true;
        assert!(share_hint(&view).contains("Receive links and text or Receive files"));
        view.sharing.receive = true;
        assert!(share_hint(&view).ends_with("Turn on Receive files on your phone to send files."));
        view.files.receive = true;
        assert!(share_hint(&view).ends_with("drop files here."));
        view.sharing.receive = false;
        assert!(share_hint(&view).ends_with("Receive links and text on your phone."));
        view.files.available = false;
        assert!(!can_send_files(&view));
    }

    #[test]
    fn a_file_says_how_far_it_is_and_waits_for_the_phone() {
        let mut view = FileView {
            id: 1,
            incoming: true,
            name: "film.mkv".into(),
            time: 0,
            done: 1_000_000,
            size: 4_000_000,
            status: FileStatus::Moving,
        };
        assert_eq!(file_progress(&view), "1.0 MB of 4.0 MB");
        assert_eq!(file(&view, true), "Receiving");
        assert_eq!(file(&view, false), "Waiting for your phone");
        view.status = FileStatus::Waiting;
        assert_eq!(file(&view, true), "Waiting");
        assert_eq!(file(&view, false), "Waiting for your phone");
        view.status = FileStatus::Ended(FileResult::Saved);
        assert_eq!(file_progress(&view), "4.0 MB");
        assert_eq!(file(&view, false), "Saved in Downloads");
    }

    #[test]
    fn a_failed_locate_keeps_the_last_fix() {
        let mut view = View::empty();
        view.find.location_failed = true;
        assert_eq!(
            find(&view.find, true, 0).1,
            "Your phone couldn't get its location."
        );
        view.find.fix = Some(crate::FixView {
            latitude: 0.0,
            longitude: 0.0,
            accuracy: 12,
            time: 0,
        });
        assert!(find(&view.find, true, 0).1.contains(" Showing "));
        view.find.location_failed = false;
        assert!(find(&view.find, true, 0).1.ends_with("within 12 m."));
    }
}
