use std::{
    io::ErrorKind,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::Arc,
    time::{Duration, Instant},
};

use tether_core::{PublicKey, Secret};
use tether_link::DirectPairing;
use tokio::{
    net::{TcpListener, TcpSocket},
    time::{sleep, timeout},
};

use crate::{
    AppHandle, Inner, StopOnDrop, connect, firewall, publish, reset,
    router::{self, Closed, Opening},
    runtime, spawn, store, tray, update_preferences,
};

const LOWEST_PORT: u16 = 20_000;
const PORTS: u16 = 25_000;
const PORTS_TO_TRY: usize = 20;
const WAITING: u32 = 64;
const LOOK_AGAIN: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_secs(60);
const RENEW: Duration = Duration::from_secs(600);
const LAST_WORDS: Duration = Duration::from_secs(2);
const FREED_WITHIN: Duration = Duration::from_secs(2);
const FREED_CHECK: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Opening,
    Everywhere,
    HomeOnly(Closed),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectView {
    pub port: u16,
    pub reach: Reach,
    pub addresses: Vec<SocketAddr>,
    pub moved: bool,
}

pub(crate) struct Direct {
    pub pairing: DirectPairing,
    pub listener: Arc<TcpListener>,
    place: Place,
    opening: Option<Opening>,
    _watch: StopOnDrop<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    local: Option<Ipv4Addr>,
    outside: Option<SocketAddrV4>,
    reach: Reach,
}

impl Place {
    fn addresses(&self, port: u16) -> Vec<SocketAddr> {
        let local = self.local.map(|address| SocketAddrV4::new(address, port));
        [local, self.outside]
            .into_iter()
            .flatten()
            .map(SocketAddr::V4)
            .collect()
    }

    fn is_unknown_to(&self, pairing: &DirectPairing) -> bool {
        pairing.phone.is_some()
            && self
                .addresses(pairing.port)
                .iter()
                .any(|address| !pairing.addresses.contains(address))
    }
}

impl Direct {
    fn start(app: &AppHandle, pairing: DirectPairing, listener: TcpListener) -> Self {
        let watch = spawn(watch(app.clone(), pairing.port));
        Self {
            pairing,
            listener: Arc::new(listener),
            place: Place {
                local: None,
                outside: None,
                reach: Reach::Opening,
            },
            opening: None,
            _watch: StopOnDrop(watch),
        }
    }

    pub fn code(&self) -> Option<String> {
        let ready = self.pairing.phone.is_none()
            && self.place.reach != Reach::Opening
            && !self.pairing.addresses.is_empty();
        ready.then(|| self.pairing.code().encode())
    }

    pub fn view(&self) -> DirectView {
        DirectView {
            port: self.pairing.port,
            reach: self.place.reach,
            addresses: self.place.addresses(self.pairing.port),
            moved: self.place.is_unknown_to(&self.pairing),
        }
    }

    pub fn paired(&mut self, app: &AppHandle, phone: PublicKey) -> Result<(), String> {
        self.pairing.phone = Some(phone);
        store::save(app.identity(), &self.pairing)
    }

    pub fn forget_phone(&mut self, app: &AppHandle) -> Result<(), String> {
        let mut fresh = new_pairing(self.pairing.port)?;
        fresh.addresses = self.place.addresses(fresh.port);
        store::save(app.identity(), &fresh)?;
        self.pairing = fresh;
        Ok(())
    }

    fn settle(&mut self, place: Place) -> bool {
        let changed = self.place != place;
        self.place = place;
        if self.pairing.phone.is_none() {
            self.pairing.addresses = place.addresses(self.pairing.port);
        }
        changed
    }
}

fn new_pairing(port: u16) -> Result<DirectPairing, String> {
    DirectPairing::create(port).map_err(|error| error.to_string())
}

fn random_port() -> Result<u16, String> {
    let random = Secret::generate().map_err(|error| error.to_string())?;
    let [high, low, ..] = *random.as_bytes();
    Ok(LOWEST_PORT + u16::from_be_bytes([high, low]) % PORTS)
}

fn hold(port: u16) -> std::io::Result<TcpSocket> {
    let socket = TcpSocket::new_v4()?;
    #[cfg(unix)]
    socket.set_reuseaddr(true)?;
    socket.bind((Ipv4Addr::UNSPECIFIED, port).into())?;
    Ok(socket)
}

fn taken(port: u16) -> String {
    format!("Another app on this PC uses port {port}.")
}

async fn hold_when_free(port: u16) -> Result<TcpSocket, String> {
    let until = Instant::now() + FREED_WITHIN;
    loop {
        match hold(port) {
            Ok(socket) => return Ok(socket),
            Err(error) if error.kind() == ErrorKind::AddrInUse && Instant::now() < until => {
                sleep(FREED_CHECK).await;
            }
            Err(_) => return Err(taken(port)),
        }
    }
}

async fn prepare(app: &AppHandle) -> Result<(DirectPairing, TcpSocket), String> {
    if let Some(saved) = store::load::<DirectPairing>(app.identity())? {
        let held = hold_when_free(saved.port).await;
        if held.is_ok() || saved.phone.is_some() {
            return held.map(|socket| (saved, socket));
        }
    }
    for _ in 0..PORTS_TO_TRY {
        let port = random_port()?;
        if let Ok(socket) = hold(port) {
            return Ok((new_pairing(port)?, socket));
        }
    }
    Err("Could not find a free port on this PC.".into())
}

pub(crate) async fn turn_on(app: AppHandle) -> Result<(), String> {
    let (pairing, socket) = prepare(&app).await?;
    let (host, port) = (app.clone(), pairing.port);
    runtime()
        .spawn_blocking(move || firewall::let_in(host.identity(), port))
        .await
        .map_err(|error| error.to_string())??;
    let listener = socket.listen(WAITING).map_err(|_| taken(pairing.port))?;
    store::save(app.identity(), &pairing)?;
    update_preferences(&app, |preferences| preferences.direct = true)?;
    {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        if inner.direct.is_none() {
            let relay = inner.pairing.take();
            let direct = Direct::start(&app, pairing, listener);
            reset(&mut inner, relay, Some(direct));
            connect(&app, &mut inner);
        }
    }
    tray::refresh(&app);
    publish(&app);
    Ok(())
}

pub(crate) async fn turn_off(app: AppHandle) -> Result<(), String> {
    update_preferences(&app, |preferences| preferences.direct = false)?;
    let direct = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        let direct = inner.direct.take();
        if direct.is_some() {
            let relay = inner.pairing.take();
            reset(&mut inner, relay, None);
            connect(&app, &mut inner);
        }
        direct
    };
    tray::refresh(&app);
    publish(&app);
    if let Some(opening) = direct.and_then(|direct| direct.opening) {
        opening.close().await;
    }
    Ok(())
}

fn saved(app: &AppHandle) -> Result<Direct, String> {
    let pairing =
        store::load::<DirectPairing>(app.identity())?.ok_or("its saved keys are missing.")?;
    if !firewall::lets_in(pairing.port) {
        return Err("Windows Firewall no longer lets your phone in.".into());
    }
    let _inside = runtime().enter();
    let listener = hold(pairing.port)
        .and_then(|socket| socket.listen(WAITING))
        .map_err(|_| taken(pairing.port))?;
    Ok(Direct::start(app, pairing, listener))
}

pub(crate) fn resume(app: &AppHandle, inner: &mut Inner) {
    if !inner.preferences.direct {
        return;
    }
    match saved(app) {
        Ok(direct) => inner.direct = Some(direct),
        Err(reason) => {
            inner.problem = Some(format!(
                "Connecting without a relay could not start. {reason} Turn it on again in Settings."
            ));
        }
    }
}

pub fn close(app: &AppHandle) {
    let direct = app.state().0.lock().expect("state lock").direct.take();
    if let Some(opening) = direct.and_then(|direct| direct.opening) {
        runtime().block_on(async {
            let _ = timeout(LAST_WORDS, opening.close()).await;
        });
    }
}

async fn watch(app: AppHandle, port: u16) {
    let mut asked: Option<(Option<Ipv4Addr>, Instant)> = None;
    let mut wait = RETRY;
    loop {
        let local = router::local_address();
        let due = asked.is_none_or(|(before, at)| before != local || at.elapsed() >= wait);
        if due {
            withdraw(&app, local).await;
            let answer = match local {
                Some(local) => router::open(local, port).await,
                None => Err(Closed::NoNetwork),
            };
            wait = if answer.is_ok() { RENEW } else { RETRY };
            asked = Some((local, Instant::now()));
            report(&app, local, answer).await;
        }
        sleep(LOOK_AGAIN).await;
    }
}

async fn withdraw(app: &AppHandle, local: Option<Ipv4Addr>) {
    let old = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        inner.direct.as_mut().and_then(|direct| {
            direct
                .opening
                .take_if(|opening| !local.is_some_and(|local| opening.is_for(local)))
        })
    };
    if let Some(old) = old {
        old.close().await;
    }
}

async fn report(app: &AppHandle, local: Option<Ipv4Addr>, answer: Result<Opening, Closed>) {
    let (opening, reach) = match answer {
        Ok(opening) => (Some(opening), Reach::Everywhere),
        Err(reason) => (None, Reach::HomeOnly(reason)),
    };
    let place = Place {
        local,
        outside: opening.as_ref().map(|opening| opening.outside),
        reach,
    };
    let (changed, unwanted) = {
        let shared = app.state();
        let mut inner = shared.0.lock().expect("state lock");
        match &mut inner.direct {
            Some(direct) => {
                direct.opening = opening.or(direct.opening.take());
                (direct.settle(place), None)
            }
            None => (false, opening),
        }
    };
    if let Some(unwanted) = unwanted {
        unwanted.close().await;
    }
    if changed {
        publish(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 20);

    fn place(local: Ipv4Addr, outside: Option<&str>) -> Place {
        Place {
            local: Some(local),
            outside: outside.map(|address| address.parse().unwrap()),
            reach: match outside {
                Some(_) => Reach::Everywhere,
                None => Reach::HomeOnly(Closed::NoRouter),
            },
        }
    }

    #[test]
    fn a_phone_needs_a_new_code_only_when_there_is_an_address_it_does_not_know() {
        let port = 30_001;
        let outside = Some("203.0.113.9:30001");
        let mut pairing = new_pairing(port).unwrap();
        let first = place(HOME, outside);
        assert_eq!(
            first.addresses(port),
            [
                "192.168.1.20:30001".parse::<SocketAddr>().unwrap(),
                "203.0.113.9:30001".parse().unwrap()
            ]
        );
        assert!(!first.is_unknown_to(&pairing));

        pairing.addresses = first.addresses(port);
        pairing.phone = Some(PublicKey::from_bytes([1; 32]));
        assert!(!first.is_unknown_to(&pairing));
        assert!(!place(HOME, None).is_unknown_to(&pairing));
        assert!(place(Ipv4Addr::new(192, 168, 1, 21), outside).is_unknown_to(&pairing));
        assert!(place(HOME, Some("203.0.113.10:30001")).is_unknown_to(&pairing));
    }

    #[test]
    fn ports_stay_clear_of_the_ones_windows_hands_out() {
        for _ in 0..200 {
            let port = random_port().unwrap();
            assert!((20_000..45_000).contains(&port), "{port}");
        }
    }

    #[tokio::test]
    async fn a_port_in_use_is_not_taken_over() {
        let used = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).await.unwrap();
        let port = used.local_addr().unwrap().port();
        assert!(hold(port).is_err());
        let freed = spawn(async move {
            sleep(Duration::from_millis(300)).await;
            drop(used);
        });
        assert!(hold_when_free(port).await.is_ok());
        freed.await.unwrap();
    }
}
