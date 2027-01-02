#[cfg(any(windows, test))]
const SET_BY_US: [&str; 10] = [
    "Action",
    "Active",
    "Dir",
    "Protocol",
    "LPort",
    "App",
    "Name",
    "Desc",
    "EmbedCtxt",
    "Edge",
];
#[cfg(any(windows, test))]
const TCP: &str = "6";

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Allows,
    Blocks,
}

#[cfg(any(windows, test))]
fn effect(rule: &str, program: &str, port: u16) -> Option<Effect> {
    let fields: Vec<(&str, &str)> = rule
        .split('|')
        .filter_map(|field| field.split_once('='))
        .collect();
    let field = |name: &str| {
        fields
            .iter()
            .find(|(field, _)| *field == name)
            .map(|(_, value)| *value)
    };
    let same_program = field("App")?.to_lowercase() == program.to_lowercase();
    let applies = same_program
        && field("Active") == Some("TRUE")
        && field("Dir") == Some("In")
        && field("Protocol").is_none_or(|protocol| protocol == TCP);
    if !applies {
        return None;
    }
    let here = field("LPort").is_none_or(|open| open == port.to_string());
    match field("Action")? {
        "Block" => Some(Effect::Blocks),
        "Allow" if here && fields.iter().all(|(name, _)| SET_BY_US.contains(name)) => {
            Some(Effect::Allows)
        }
        _ => None,
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Found {
    allowed: bool,
    blocked: bool,
}

#[cfg(any(windows, test))]
fn judge(rules: impl IntoIterator<Item = String>, program: &str, port: u16) -> Found {
    rules
        .into_iter()
        .filter_map(|rule| effect(&rule, program, port))
        .fold(Found::default(), |found, effect| Found {
            allowed: found.allowed || effect == Effect::Allows,
            blocked: found.blocked || effect == Effect::Blocks,
        })
}

#[cfg(any(windows, test))]
fn adding(name: &str, program: &str, port: u16) -> String {
    format!(
        r#"advfirewall firewall add rule name="{name}" dir=in action=allow enable=yes profile=any protocol=TCP localport={port} program="{program}""#
    )
}

#[cfg(any(windows, test))]
fn clearing(program: &str) -> String {
    format!(r#"advfirewall firewall delete rule name=all dir=in program="{program}""#)
}

#[cfg(windows)]
mod system {
    use std::os::windows::ffi::OsStringExt;

    use windows_registry::LOCAL_MACHINE;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, MAX_PATH, WAIT_OBJECT_0},
        System::{
            Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            },
            SystemInformation::GetSystemDirectoryW,
            Threading::{GetExitCodeProcess, WaitForSingleObject},
        },
        UI::{
            Shell::{
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_HIDE,
        },
    };

    use super::{Found, adding, clearing, judge};
    use crate::host::Identity;

    const RULES: &str =
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
    const PATIENCE: u32 = 30_000;
    const DECLINED: &str =
        "Windows Firewall has to let your phone in, and that needs an administrator's approval.";
    const NOT_CHANGED: &str = "Windows Firewall could not be changed, so your phone can't get in.";

    fn program() -> Result<String, String> {
        let path = std::env::current_exe().map_err(|error| error.to_string())?;
        path.to_str()
            .filter(|path| !path.contains('"'))
            .map(str::to_owned)
            .ok_or_else(|| NOT_CHANGED.into())
    }

    fn found(program: &str, port: u16) -> Found {
        let rules = LOCAL_MACHINE.open(RULES).and_then(|key| {
            Ok(key
                .values()?
                .filter_map(|(_, value)| String::try_from(value).ok())
                .collect::<Vec<_>>())
        });
        judge(rules.unwrap_or_default(), program, port)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn netsh() -> Result<Vec<u16>, String> {
        let mut folder = [0_u16; MAX_PATH as usize];
        let length = unsafe { GetSystemDirectoryW(folder.as_mut_ptr(), MAX_PATH) } as usize;
        if length == 0 || length >= folder.len() {
            return Err(NOT_CHANGED.into());
        }
        let folder = std::ffi::OsString::from_wide(&folder[..length]);
        Ok(wide(&format!(r"{}\netsh.exe", folder.to_string_lossy())))
    }

    fn run_as_administrator(arguments: &str) -> Result<(), String> {
        let (verb, file, arguments) = (wide("runas"), netsh()?, wide(arguments));
        let mut what = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: arguments.as_ptr(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        if unsafe { ShellExecuteExW(&mut what) } == 0 {
            let declined = unsafe { GetLastError() } == ERROR_CANCELLED;
            return Err(if declined { DECLINED } else { NOT_CHANGED }.into());
        }
        if what.hProcess.is_null() {
            return Err(NOT_CHANGED.into());
        }
        let mut code = 1;
        let finished = unsafe {
            let waited = WaitForSingleObject(what.hProcess, PATIENCE);
            GetExitCodeProcess(what.hProcess, &mut code);
            CloseHandle(what.hProcess);
            waited == WAIT_OBJECT_0
        };
        if finished && code == 0 {
            Ok(())
        } else {
            Err(NOT_CHANGED.into())
        }
    }

    pub fn lets_in(port: u16) -> bool {
        program().is_ok_and(|program| {
            let found = found(&program, port);
            found.allowed && !found.blocked
        })
    }

    fn change(identity: &Identity, port: u16) -> Result<(), String> {
        let program = program()?;
        if found(&program, port).blocked {
            run_as_administrator(&clearing(&program))?;
        }
        if !found(&program, port).allowed {
            let name = format!("{} direct connection (testing)", identity.name);
            run_as_administrator(&adding(&name, &program, port))?;
        }
        lets_in(port)
            .then_some(())
            .ok_or_else(|| NOT_CHANGED.into())
    }

    pub fn let_in(identity: &Identity, port: u16) -> Result<(), String> {
        if lets_in(port) {
            return Ok(());
        }
        let how = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        let ready = unsafe { CoInitializeEx(std::ptr::null(), how) } >= 0;
        let changed = change(identity, port);
        if ready {
            unsafe { CoUninitialize() };
        }
        changed
    }
}

#[cfg(windows)]
pub use system::{let_in, lets_in};

#[cfg(not(windows))]
pub fn lets_in(_: u16) -> bool {
    true
}

#[cfg(not(windows))]
pub fn let_in(_: &crate::host::Identity, _: u16) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = r"C:\Users\Sam\AppData\Local\Tether Native\tether-native.exe";
    const OURS: &str = r"v2.33|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=30001|App=C:\users\sam\AppData\Local\Tether Native\tether-native.exe|Name=Tether direct connection (testing)|";

    fn found(rules: &[String]) -> (bool, bool) {
        let found = judge(rules.iter().cloned(), PROGRAM, 30_001);
        (found.allowed, found.blocked)
    }

    #[test]
    fn the_rule_that_tether_adds_lets_the_phone_in() {
        assert_eq!(found(&[OURS.into()]), (true, false));
        assert_eq!(found(&[]), (false, false));
    }

    #[test]
    fn a_narrower_rule_is_not_enough() {
        for (from, to) in [
            ("LPort=30001", "LPort=30002"),
            ("Active=TRUE", "Active=FALSE"),
            ("Dir=In", "Dir=Out"),
            ("Protocol=6", "Protocol=17"),
            ("tether-native.exe", "other.exe"),
            ("|Name", "|Profile=Private|Name"),
            ("|Name", "|RA4=LocalSubnet|Name"),
        ] {
            assert_eq!(found(&[OURS.replace(from, to)]), (false, false), "{to}");
        }
    }

    #[test]
    fn a_block_for_the_app_is_noticed_beside_the_rule() {
        let block = format!(
            "v2.33|Action=Block|Active=TRUE|Dir=In|Protocol=6|Profile=Public|App={PROGRAM}|Name=tether-native|Defer=User|"
        );
        assert_eq!(found(&[OURS.into(), block.clone()]), (true, true));
        let other = block.replace("tether-native.exe", "other.exe");
        assert_eq!(found(&[OURS.into(), other]), (true, false));
        let udp = block.replace("Protocol=6", "Protocol=17");
        assert_eq!(found(&[OURS.into(), udp]), (true, false));
    }

    #[test]
    fn only_this_program_and_port_are_named() {
        let rule = adding("Tether direct connection (testing)", PROGRAM, 30_001);
        assert!(rule.contains("protocol=TCP localport=30001 "));
        assert!(rule.ends_with(&format!("program=\"{PROGRAM}\"")));
        assert!(clearing(PROGRAM).ends_with(&format!("dir=in program=\"{PROGRAM}\"")));
    }
}
