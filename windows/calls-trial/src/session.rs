use std::{
    env,
    fs::File,
    io::{self, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use windows::{
    ApplicationModel::Calls::{
        PhoneCall, PhoneCallAudioDevice, PhoneCallOperationStatus, PhoneCallStatus, PhoneLine,
        PhoneLineTransportDevice, TransportDeviceAudioRoutingStatus,
    },
    Devices::Enumeration::DeviceAccessStatus,
    core::{HSTRING, Result},
};

use crate::{
    access,
    phone::{self, Lines, Paired},
};

const POLL: Duration = Duration::from_millis(400);
const HELP: &str = "
Type a letter and press Enter:
  c NUMBER   call a number, for example: c 01234567890
  a          answer
  d          decline
  h          hang up
  m          mute or unmute this PC's microphone
  s          move the sound between this PC and the phone
  q          stop, and give the calls back to the phone
";

fn call_status(status: PhoneCallStatus) -> &'static str {
    match status {
        PhoneCallStatus::Incoming => "ringing",
        PhoneCallStatus::Dialing => "dialling",
        PhoneCallStatus::Talking => "connected",
        PhoneCallStatus::Held => "on hold",
        PhoneCallStatus::Ended => "ended",
        _ => "lost",
    }
}

fn sound(device: PhoneCallAudioDevice) -> &'static str {
    match device {
        PhoneCallAudioDevice::LocalDevice => "this PC",
        PhoneCallAudioDevice::RemoteDevice => "the phone",
        _ => "an unknown place",
    }
}

fn outcome(result: Result<PhoneCallOperationStatus>) -> String {
    match result {
        Ok(PhoneCallOperationStatus::Succeeded) => "done".into(),
        Ok(PhoneCallOperationStatus::TimedOut) => "the phone did not reply in time".into(),
        Ok(PhoneCallOperationStatus::ConnectionLost) => "the Bluetooth link was lost".into(),
        Ok(PhoneCallOperationStatus::InvalidCallState) => "not possible at this moment".into(),
        Ok(_) => "refused".into(),
        Err(error) => format!("error ({error})"),
    }
}

fn read_line() -> Option<String> {
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_owned()),
    }
}

fn choose(mut phones: Vec<Paired>) -> Option<Paired> {
    if phones.len() < 2 {
        return phones.pop();
    }
    for (index, phone) in phones.iter().enumerate() {
        println!("  {}  {}", index + 1, phone.name);
    }
    loop {
        print!("Which phone? Type its number: ");
        let _ = io::stdout().flush();
        let index = read_line()?.parse::<usize>().unwrap_or(0);
        if (1..=phones.len()).contains(&index) {
            return Some(phones.swap_remove(index - 1));
        }
    }
}

fn active_call(line: &PhoneLine) -> Option<PhoneCall> {
    let calls = line
        .GetAllActivePhoneCalls()
        .and_then(|found| found.AllActivePhoneCalls())
        .ok()?;
    calls.into_iter().find(|call| {
        !matches!(
            call.Status(),
            Ok(PhoneCallStatus::Ended | PhoneCallStatus::Lost) | Err(_)
        )
    })
}

fn describe(call: &PhoneCall) -> Result<String> {
    let info = call.GetPhoneCallInfo()?;
    let name = info.DisplayName()?.to_string();
    let number = info.PhoneNumber()?.to_string();
    let who = [name, number]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("unknown caller".into());
    let muted = if call.IsMuted()? { ", muted" } else { "" };
    Ok(format!(
        "Call with {who}: {}, sound on {}{muted}",
        call_status(call.Status()?),
        sound(call.AudioDevice()?)
    ))
}

fn other_place(call: &PhoneCall) -> Result<PhoneCallAudioDevice> {
    Ok(match call.AudioDevice()? {
        PhoneCallAudioDevice::LocalDevice => PhoneCallAudioDevice::RemoteDevice,
        _ => PhoneCallAudioDevice::LocalDevice,
    })
}

fn act(line: &PhoneLine, command: &str) {
    let (letter, rest) = command.split_once(' ').unwrap_or((command, ""));
    if letter == "c" {
        let number = rest.trim();
        if number.is_empty() {
            println!("Add the number, for example: c 01234567890");
            return;
        }
        let dialled = line
            .DialWithResultAsync(&HSTRING::from(number), &HSTRING::new())
            .and_then(|dial| dial.join())
            .and_then(|dial| dial.DialCallStatus());
        println!("Call: {}", outcome(dialled));
        return;
    }
    let Some(call) = active_call(line) else {
        println!("There is no call.");
        return;
    };
    match letter {
        "a" => println!("Answer: {}", outcome(call.AcceptIncoming())),
        "d" => println!("Decline: {}", outcome(call.RejectIncoming())),
        "h" => println!("Hang up: {}", outcome(call.End())),
        "m" if call.IsMuted().unwrap_or(false) => println!("Unmute: {}", outcome(call.Unmute())),
        "m" => println!("Mute: {}", outcome(call.Mute())),
        "s" => println!(
            "Move the sound: {}",
            outcome(other_place(&call).and_then(|place| call.ChangeAudioDevice(place)))
        ),
        _ => println!("{HELP}"),
    }
}

fn connect(phone: &Paired) -> Result<Option<(PhoneLineTransportDevice, PhoneLine)>> {
    let device = PhoneLineTransportDevice::FromId(&phone.id)?;
    let access = device.RequestAccessAsync()?.join()?;
    println!("Access to {}: {}", phone.name, phone::access_name(access));
    if access != DeviceAccessStatus::Allowed {
        println!("Another app, such as Phone Link, may be handling this phone's calls.");
        println!(
            "Turn calls off there, or remove the phone in Bluetooth settings and pair it again."
        );
        return Ok(None);
    }
    let lines = Lines::watch()?;
    device.RegisterApp()?;
    if !device.IsRegistered()? {
        println!("Windows did not register this app for the phone's calls.");
        return Ok(None);
    }
    println!("Registered. Connecting...");
    println!("Connected: {}", device.ConnectAsync()?.join()?);
    let Some(line) = lines.wait_for(&phone.id)? else {
        println!(
            "The phone's line did not appear. Is Phone calls on for this PC in the phone's Bluetooth settings?"
        );
        device.UnregisterApp()?;
        return Ok(None);
    };
    let routing = match device.AudioRoutingStatus()? {
        TransportDeviceAudioRoutingStatus::CanRouteToLocalDevice => "yes",
        TransportDeviceAudioRoutingStatus::CannotRouteToLocalDevice => "no",
        _ => "unknown",
    };
    println!("Line: {}", line.DisplayName()?);
    println!("Can dial: {}", line.CanDial()?);
    println!("Sound can come to this PC: {routing}");
    Ok(Some((device, line)))
}

fn follow(line: &PhoneLine) {
    let (sender, commands) = mpsc::channel();
    thread::spawn(move || {
        while let Some(command) = read_line() {
            let last = command == "q";
            if sender.send(command).is_err() || last {
                break;
            }
        }
    });
    let mut last = String::new();
    loop {
        match commands.recv_timeout(POLL) {
            Ok(command) if command == "q" => return,
            Ok(command) => act(line, &command),
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let now = match active_call(line) {
            Some(call) => describe(&call).unwrap_or_else(|error| format!("Call: {error}")),
            None => "No call.".into(),
        };
        if now != last {
            println!("{now}");
            last = now;
        }
    }
}

fn pause() {
    println!("\nPress Enter to close.");
    read_line();
}

pub fn run() -> Result<()> {
    let lock = File::create(env::temp_dir().join("tether-calls-trial.lock"));
    if !lock.as_ref().is_ok_and(|file| file.try_lock().is_ok()) {
        return Ok(());
    }
    println!("Tether Calls Trial\n");
    let result = trial();
    if let Err(error) = &result {
        println!("Stopped: {error}");
    }
    pause();
    result
}

fn trial() -> Result<()> {
    if access::identity().is_none() {
        println!("Windows does not see this as an installed app. Run Install first.");
        return Ok(());
    }
    if access::capability("phoneCall") == "denied in Windows settings" {
        println!(
            "Turn on phone calls in Settings, Privacy & security, Phone calls. Then open this again."
        );
        return Ok(());
    }
    let Some(phone) = choose(phone::paired()?) else {
        println!("No phone found. Pair it in Settings, Bluetooth & devices, then open this again.");
        return Ok(());
    };
    let Some((device, line)) = connect(&phone)? else {
        return Ok(());
    };
    println!("{HELP}");
    follow(&line);
    device.UnregisterApp()?;
    println!("The phone has its calls back.");
    Ok(())
}
