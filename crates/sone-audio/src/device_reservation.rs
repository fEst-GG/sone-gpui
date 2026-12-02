use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use zbus::fdo::{RequestNameFlags, RequestNameReply};

const INTERFACE: &str = "org.freedesktop.ReserveDevice1";
// Above WirePlumber (-20) and PulseAudio (0), whose owners only release the
// card to a higher priority.
const PRIORITY: i32 = 10;
const METHOD_TIMEOUT: Duration = Duration::from_secs(2);
pub(crate) const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(3);
const BUSY_OPEN_ATTEMPTS: u32 = 10;
const BUSY_OPEN_DELAY: Duration = Duration::from_millis(50);

struct NameGuard {
    connection: zbus::Connection,
    name: String,
}

impl Drop for NameGuard {
    fn drop(&mut self) {
        match zbus::block_on(self.connection.release_name(self.name.as_str())) {
            Ok(_) => log::info!("[reserve] released {}", self.name),
            Err(e) => log::warn!("[reserve] releasing {}: {e}", self.name),
        }
    }
}

// A request that outlives the wait still lands here, so the card stays
// reserved for as long as the holder lives instead of being handed straight
// back to the sound server.
pub(crate) struct DeviceReservation {
    name_guard: Arc<Mutex<Option<NameGuard>>>,
}

impl DeviceReservation {
    pub(crate) fn acquire(device: &str) -> Option<Self> {
        let card = resolve_card_index(device, Path::new("/proc/asound"))?;
        Some(Self::acquire_on(None, card, device, ACQUIRE_TIMEOUT))
    }

    pub(crate) fn acquire_on(
        bus_address: Option<String>,
        card: u32,
        device: &str,
        wait: Duration,
    ) -> Self {
        let reservation = Self {
            name_guard: Arc::default(),
        };
        let name_guard = Arc::clone(&reservation.name_guard);
        let (completion_tx, completion_rx) = mpsc::channel();
        let device_name = device.to_string();
        let spawn_result = std::thread::Builder::new()
            .name("device-reservation".into())
            .spawn(move || {
                match zbus::block_on(request(bus_address, card, device_name.clone())) {
                    Ok(guard) => {
                        log::info!("[reserve] acquired {}", guard.name);
                        *name_guard.lock().unwrap_or_else(|e| e.into_inner()) = Some(guard);
                    }
                    Err(e) => {
                        log::warn!("[reserve] could not reserve Audio{card} for {device_name}: {e}")
                    }
                }
                let _ = completion_tx.send(());
            });
        if let Err(e) = spawn_result {
            log::warn!("[reserve] could not start reserving {device}: {e}");
        } else {
            match completion_rx.recv_timeout(wait) {
                Ok(()) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    log::warn!("[reserve] no answer reserving Audio{card} for {device} yet")
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    log::warn!("[reserve] reserving Audio{card} for {device} stopped")
                }
            }
        }
        reservation
    }
}

#[cfg(test)]
impl DeviceReservation {
    pub(crate) fn is_held(&self) -> bool {
        self.name_guard
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    pub(crate) fn unique_name(&self) -> Option<String> {
        let name_guard = self.name_guard.lock().unwrap_or_else(|e| e.into_inner());
        name_guard
            .as_ref()?
            .connection
            .unique_name()
            .map(|name| name.to_string())
    }
}

async fn request(
    bus_address: Option<String>,
    card: u32,
    device: String,
) -> Result<NameGuard, String> {
    let name = format!("{INTERFACE}.Audio{card}");
    let path = format!("/org/freedesktop/ReserveDevice1/Audio{card}");
    let builder = match bus_address {
        Some(address) => zbus::connection::Builder::address(address.as_str()),
        None => zbus::connection::Builder::session(),
    };
    let connection = builder
        .method_timeout(METHOD_TIMEOUT)
        .serve_at(path.as_str(), ReservedDevice { device })
        .build()
        .await
        .map_err(|e| format!("bus: {e}"))?;

    match connection
        .request_name_with_flags(name.as_str(), RequestNameFlags::DO_NOT_QUEUE)
        .await
    {
        Ok(RequestNameReply::PrimaryOwner) => return Ok(NameGuard { connection, name }),
        Ok(_) | Err(zbus::Error::NameTaken) => {}
        Err(e) => return Err(format!("RequestName: {e}")),
    }
    let release = connection
        .call_method(
            Some(name.as_str()),
            path.as_str(),
            Some(INTERFACE),
            "RequestRelease",
            &(PRIORITY,),
        )
        .await
        .and_then(|reply| reply.body().deserialize::<bool>());
    let flags = match release {
        Ok(true) => RequestNameFlags::DO_NOT_QUEUE | RequestNameFlags::REPLACE_EXISTING,
        Ok(false) => return Err("the owner refused to release it".into()),
        Err(e) if is_owner_gone(&e) => {
            RequestNameFlags::DO_NOT_QUEUE | RequestNameFlags::REPLACE_EXISTING
        }
        Err(e) => return Err(format!("RequestRelease: {e}")),
    };
    match connection
        .request_name_with_flags(name.as_str(), flags)
        .await
    {
        Ok(RequestNameReply::PrimaryOwner) => Ok(NameGuard { connection, name }),
        Ok(_) | Err(zbus::Error::NameTaken) => Err("another client still owns it".into()),
        Err(e) => Err(format!("RequestName: {e}")),
    }
}

// A slow or silent owner counts as a refusal, since it may still be playing;
// only an owner that left the bus is replaced.
fn is_owner_gone(error: &zbus::Error) -> bool {
    let zbus::Error::FDO(error) = error else {
        return false;
    };
    matches!(
        **error,
        zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
    )
}

struct ReservedDevice {
    device: String,
}

#[zbus::interface(name = "org.freedesktop.ReserveDevice1")]
impl ReservedDevice {
    fn request_release(&self, priority: i32) -> bool {
        log::info!(
            "[reserve] refusing to release {} (priority {priority})",
            self.device
        );
        false
    }

    #[zbus(property)]
    fn priority(&self) -> i32 {
        PRIORITY
    }

    #[zbus(property)]
    fn application_name(&self) -> String {
        "SONE".into()
    }

    #[zbus(property)]
    fn application_device_name(&self) -> String {
        self.device.clone()
    }
}

// ALSA names the card by index or by id: `hw:1,0`, `front:2`, `hw:sofhdadsp,3`,
// `hw:CARD=Audio,DEV=0`.
pub(crate) fn resolve_card_index(device: &str, asound_dir: &Path) -> Option<u32> {
    let (_, args) = device.split_once(':')?;
    let card = args
        .split(',')
        .find_map(|arg| arg.strip_prefix("CARD="))
        .or_else(|| args.split(',').next().filter(|arg| !arg.contains('=')))?
        .trim_matches('"');
    if let Ok(index) = card.parse() {
        return Some(index);
    }
    let is_card_id = !card.is_empty()
        && card
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !is_card_id {
        return None;
    }
    let target = std::fs::read_link(asound_dir.join(card)).ok()?;
    target.to_str()?.strip_prefix("card")?.parse().ok()
}

// The sound server that just handed the card over may still be closing it.
pub(crate) fn retry_while_busy<T>(
    mut opener: impl FnMut() -> Result<T, alsa::Error>,
) -> Result<T, alsa::Error> {
    let mut attempt = 1;
    loop {
        match opener() {
            Err(e) if e.errno() == libc::EBUSY && attempt < BUSY_OPEN_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(BUSY_OPEN_DELAY);
            }
            result => return result,
        }
    }
}

#[cfg(test)]
pub(crate) mod private_bus;
#[cfg(test)]
mod tests;
