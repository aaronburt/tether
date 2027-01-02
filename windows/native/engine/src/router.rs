use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::Duration,
};

use igd_next::{
    AddPortError, PortMappingProtocol, SearchOptions,
    aio::{
        Gateway,
        tokio::{Tokio, search_gateway},
    },
};
use tokio::time::timeout;

const SEARCH: Duration = Duration::from_secs(4);
const ANSWER: Duration = Duration::from_secs(5);
const LEASE: u32 = 3600;
const UNTIL_REMOVED: u32 = 0;
const OUTSIDE: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 9);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    NoNetwork,
    NoRouter,
    Refused,
    PortTaken,
    NotPublic(Ipv4Addr),
}

pub struct Opening {
    gateway: Gateway<Tokio>,
    port: u16,
    local: Ipv4Addr,
    pub outside: SocketAddrV4,
}

pub fn local_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(OUTSIDE).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_unspecified() && !address.is_loopback() => Some(address),
        _ => None,
    }
}

fn is_public(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    let shared = first == 100 && (64..128).contains(&second);
    let reserved = first == 0 || first >= 224 || (first, second, third) == (192, 0, 0);
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || shared
        || reserved)
}

async fn answered<T, E>(
    work: impl Future<Output = Result<T, E>>,
    unanswered: Closed,
) -> Result<Result<T, E>, Closed> {
    timeout(ANSWER, work).await.map_err(|_| unanswered)
}

async fn map(gateway: &Gateway<Tokio>, local: SocketAddr) -> Result<(), Closed> {
    let port = local.port();
    for lease in [LEASE, UNTIL_REMOVED] {
        let asked = gateway.add_port(PortMappingProtocol::TCP, port, local, lease, "Tether");
        match answered(asked, Closed::Refused).await? {
            Ok(()) => return Ok(()),
            Err(AddPortError::OnlyPermanentLeasesSupported) => {}
            Err(AddPortError::PortInUse) => return Err(Closed::PortTaken),
            Err(_) => return Err(Closed::Refused),
        }
    }
    Err(Closed::Refused)
}

async fn open_with(options: SearchOptions, local: Ipv4Addr, port: u16) -> Result<Opening, Closed> {
    let gateway = search_gateway(options)
        .await
        .map_err(|_| Closed::NoRouter)?;
    let outside = match answered(gateway.get_external_ip(), Closed::Refused).await? {
        Ok(IpAddr::V4(address)) => address,
        _ => return Err(Closed::Refused),
    };
    if !is_public(outside) {
        return Err(Closed::NotPublic(outside));
    }
    map(&gateway, SocketAddr::from((local, port))).await?;
    Ok(Opening {
        gateway,
        port,
        local,
        outside: SocketAddrV4::new(outside, port),
    })
}

pub async fn open(local: Ipv4Addr, port: u16) -> Result<Opening, Closed> {
    let mut options = SearchOptions::default();
    options.bind_addr = SocketAddr::from((local, 0));
    options.timeout = Some(SEARCH);
    open_with(options, local, port).await
}

impl Opening {
    pub fn is_for(&self, local: Ipv4Addr) -> bool {
        self.local == local
    }

    pub async fn close(self) {
        let asked = self
            .gateway
            .remove_port(PortMappingProtocol::TCP, self.port);
        let _ = timeout(ANSWER, asked).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, UdpSocket},
    };

    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;
    const PUBLIC: &str = "203.0.113.9";

    #[derive(Clone, Copy)]
    struct Manners {
        address: &'static str,
        refuses_leases: bool,
        taken: bool,
    }

    const POLITE: Manners = Manners {
        address: PUBLIC,
        refuses_leases: false,
        taken: false,
    };

    type Asked = Arc<Mutex<Vec<String>>>;

    fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
        let from = text.find(start).map_or(text.len(), |at| at + start.len());
        text[from..].split(end).next().unwrap_or_default()
    }

    fn fault(code: u16) -> (u16, String) {
        let body = format!(
            r#"<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail><UPnPError xmlns="urn:schemas-upnp-org:control-1-0"><errorCode>{code}</errorCode><errorDescription>no</errorDescription></UPnPError></detail></s:Fault></s:Body></s:Envelope>"#
        );
        (500, body)
    }

    fn done(action: &str, inner: &str) -> (u16, String) {
        let body = format!(
            r#"<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:{action}Response xmlns:u="urn:schemas-upnp-org:service:WANIPConnection:1">{inner}</u:{action}Response></s:Body></s:Envelope>"#
        );
        (200, body)
    }

    fn action_list() -> String {
        let action = |name: &str, arguments: &[&str]| {
            let arguments: String = arguments
                .iter()
                .map(|name| {
                    format!("<argument><name>{name}</name><direction>in</direction></argument>")
                })
                .collect();
            format!("<action><name>{name}</name><argumentList>{arguments}</argumentList></action>")
        };
        let mapping = ["NewRemoteHost", "NewExternalPort", "NewProtocol"];
        let adding = [
            "NewRemoteHost",
            "NewExternalPort",
            "NewProtocol",
            "NewInternalPort",
            "NewInternalClient",
            "NewEnabled",
            "NewPortMappingDescription",
            "NewLeaseDuration",
        ];
        format!(
            r#"<?xml version="1.0"?><scpd xmlns="urn:schemas-upnp-org:service-1-0"><actionList>{}{}{}</actionList></scpd>"#,
            action("GetExternalIPAddress", &[]),
            action("AddPortMapping", &adding),
            action("DeletePortMapping", &mapping),
        )
    }

    fn answer(request: &str, manners: Manners, asked: &Asked) -> (u16, String) {
        if request.starts_with("GET /root.xml") {
            return (
                200,
                r#"<?xml version="1.0"?><root xmlns="urn:schemas-upnp-org:device-1-0"><device><deviceType>urn:schemas-upnp-org:device:InternetGatewayDevice:1</deviceType><deviceList><device><deviceType>urn:schemas-upnp-org:device:WANDevice:1</deviceType><deviceList><device><deviceType>urn:schemas-upnp-org:device:WANConnectionDevice:1</deviceType><serviceList><service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><serviceId>urn:upnp-org:serviceId:WANIPConn1</serviceId><controlURL>/control</controlURL><eventSubURL>/events</eventSubURL><SCPDURL>/actions.xml</SCPDURL></service></serviceList></device></deviceList></device></deviceList></device></root>"#.into(),
            );
        }
        if request.starts_with("GET /actions.xml") {
            return (200, action_list());
        }
        let action = between(request, "WANIPConnection:1#", "\"").to_owned();
        let lease = between(request, "<NewLeaseDuration>", "<").to_owned();
        asked.lock().unwrap().push(match action.as_str() {
            "AddPortMapping" => format!(
                "{action} {} to {} for {lease}",
                between(request, "<NewExternalPort>", "<"),
                between(request, "<NewInternalClient>", "<"),
            ),
            _ => action.clone(),
        });
        match action.as_str() {
            "GetExternalIPAddress" => done(
                &action,
                &format!(
                    "<NewExternalIPAddress>{}</NewExternalIPAddress>",
                    manners.address
                ),
            ),
            "AddPortMapping" if manners.taken => fault(718),
            "AddPortMapping" if manners.refuses_leases && lease != "0" => fault(725),
            _ => done(&action, ""),
        }
    }

    async fn router(manners: Manners) -> (SearchOptions, Asked) {
        let search = UdpSocket::bind((HOME, 0)).await.unwrap();
        let pages = TcpListener::bind((HOME, 0)).await.unwrap();
        let found = search.local_addr().unwrap();
        let location = format!("http://{}/root.xml", pages.local_addr().unwrap());
        let asked = Asked::default();
        tokio::spawn(async move {
            let mut question = [0; 2048];
            while let Ok((_, from)) = search.recv_from(&mut question).await {
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nLOCATION: {location}\r\n\r\n"
                );
                let _ = search.send_to(reply.as_bytes(), from).await;
            }
        });
        let heard = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = pages.accept().await {
                let mut request = String::new();
                let mut part = [0; 4096];
                loop {
                    let length = stream.read(&mut part).await.unwrap_or(0);
                    request += &String::from_utf8_lossy(&part[..length]);
                    let body = request.split_once("\r\n\r\n").map(|(_, body)| body.len());
                    let wanted = between(&request.to_lowercase(), "content-length: ", "\r\n")
                        .parse()
                        .unwrap_or(0);
                    if length == 0 || body.is_some_and(|length| length >= wanted) {
                        break;
                    }
                }
                let (status, body) = answer(&request, manners, &heard);
                let reply = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        let mut options = SearchOptions::default();
        options.bind_addr = SocketAddr::from((HOME, 0));
        options.broadcast_address = found;
        options.allowed_gateway_ips = vec![HOME.into()];
        options.timeout = Some(SEARCH);
        (options, asked)
    }

    async fn ask(manners: Manners) -> (Result<Opening, Closed>, Asked) {
        let (options, asked) = router(manners).await;
        (open_with(options, HOME, 30_001).await, asked)
    }

    #[tokio::test]
    async fn the_router_opens_the_port_for_an_hour_and_closes_it_again() {
        let (opening, asked) = ask(POLITE).await;
        let Ok(opening) = opening else {
            panic!("the router opened nothing: {asked:?}");
        };
        assert_eq!(opening.outside.to_string(), "203.0.113.9:30001");
        assert!(opening.is_for(HOME) && !opening.is_for(Ipv4Addr::new(192, 168, 1, 20)));
        opening.close().await;
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "GetExternalIPAddress",
                "AddPortMapping 30001 to 127.0.0.1 for 3600",
                "DeletePortMapping"
            ]
        );
    }

    #[tokio::test]
    async fn a_router_that_keeps_ports_open_until_told_is_asked_that_way() {
        let (opening, asked) = ask(Manners {
            refuses_leases: true,
            ..POLITE
        })
        .await;
        assert!(opening.is_ok());
        assert_eq!(
            asked.lock().unwrap().last().unwrap(),
            "AddPortMapping 30001 to 127.0.0.1 for 0"
        );
    }

    #[tokio::test]
    async fn a_port_used_by_something_else_is_left_alone() {
        let (opening, asked) = ask(Manners {
            taken: true,
            ..POLITE
        })
        .await;
        assert_eq!(opening.err(), Some(Closed::PortTaken));
        assert!(
            !asked
                .lock()
                .unwrap()
                .iter()
                .any(|what| what.starts_with("Delete"))
        );
    }

    #[tokio::test]
    async fn a_router_behind_another_one_opens_nothing() {
        for address in ["192.168.0.2", "10.1.2.3", "100.72.0.1", "0.0.0.0"] {
            let (opening, asked) = ask(Manners { address, ..POLITE }).await;
            assert_eq!(
                opening.err(),
                Some(Closed::NotPublic(address.parse().unwrap()))
            );
            assert_eq!(asked.lock().unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn silence_means_there_is_no_router_to_ask() {
        let silent = UdpSocket::bind((HOME, 0)).await.unwrap();
        let mut options = SearchOptions::default();
        options.bind_addr = SocketAddr::from((HOME, 0));
        options.broadcast_address = silent.local_addr().unwrap();
        options.timeout = Some(Duration::from_millis(200));
        let opening = open_with(options, HOME, 30_001).await;
        assert_eq!(opening.err(), Some(Closed::NoRouter));
    }

    #[test]
    fn only_addresses_others_can_reach_are_public() {
        for address in ["8.8.8.8", "100.63.0.1", "100.128.0.1", "172.32.0.1"] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
        for address in [
            "127.0.0.1",
            "169.254.1.1",
            "172.16.0.1",
            "192.0.0.4",
            "224.0.0.1",
            "255.255.255.255",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
    }
}
