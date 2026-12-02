use std::sync::{Arc, Mutex};

use zbus::fdo::RequestNameFlags;

use super::private_bus::PrivateBus;
use super::*;

const CARD: u32 = 3;
const NAME: &str = "org.freedesktop.ReserveDevice1.Audio3";
const PATH: &str = "/org/freedesktop/ReserveDevice1/Audio3";

struct FakeOwner {
    is_releasing: bool,
    priorities: Arc<Mutex<Vec<i32>>>,
}

#[zbus::interface(name = "org.freedesktop.ReserveDevice1")]
impl FakeOwner {
    fn request_release(&self, priority: i32) -> bool {
        self.priorities.lock().unwrap().push(priority);
        self.is_releasing
    }
}

struct FakeVanishingOwner;

#[zbus::interface(name = "org.freedesktop.ReserveDevice1")]
impl FakeVanishingOwner {
    async fn request_release(
        &self,
        _priority: i32,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> zbus::fdo::Result<bool> {
        let bus = zbus::fdo::DBusProxy::new(connection).await?;
        bus.release_name(NAME.try_into()?).await?;
        Err(zbus::fdo::Error::ServiceUnknown("left the bus".into()))
    }
}

struct FakeFailingOwner;

#[zbus::interface(name = "org.freedesktop.ReserveDevice1")]
impl FakeFailingOwner {
    fn request_release(&self, _priority: i32) -> zbus::fdo::Result<bool> {
        Err(zbus::fdo::Error::Failed("still using it".into()))
    }
}

fn own_card<T: zbus::object_server::Interface>(
    bus: &PrivateBus,
    owner: T,
    flags: RequestNameFlags,
) -> zbus::Connection {
    zbus::block_on(async {
        let connection = zbus::connection::Builder::address(bus.address.as_str())
            .serve_at(PATH, owner)
            .build()
            .await?;
        connection.request_name_with_flags(NAME, flags).await?;
        zbus::Result::Ok(connection)
    })
    .expect("fake owner")
}

fn own_card_with(bus: &PrivateBus, is_releasing: bool) -> (zbus::Connection, Arc<Mutex<Vec<i32>>>) {
    let priorities = Arc::new(Mutex::new(Vec::new()));
    let owner = FakeOwner {
        is_releasing,
        priorities: Arc::clone(&priorities),
    };
    let flags = RequestNameFlags::DO_NOT_QUEUE | RequestNameFlags::ALLOW_REPLACEMENT;
    (own_card(bus, owner, flags), priorities)
}

fn reserve(bus: &PrivateBus) -> DeviceReservation {
    DeviceReservation::acquire_on(Some(bus.address.clone()), CARD, "hw:3,0", ACQUIRE_TIMEOUT)
}

#[test]
fn a_free_card_is_reserved_until_the_reservation_is_dropped() {
    let bus = PrivateBus::start();

    let reservation = reserve(&bus);

    assert!(reservation.is_held());
    assert_eq!(bus.owner_of(NAME), reservation.unique_name());
    drop(reservation);
    assert_eq!(bus.owner_of(NAME), None);
}

#[test]
fn an_owner_that_releases_the_card_hands_it_over() {
    let bus = PrivateBus::start();
    let (_owner, priorities) = own_card_with(&bus, true);

    let reservation = reserve(&bus);

    assert!(reservation.is_held());
    assert_eq!(*priorities.lock().unwrap(), [PRIORITY]);
    assert_eq!(bus.owner_of(NAME), reservation.unique_name());
    drop(reservation);
    assert_eq!(bus.owner_of(NAME), None);
}

#[test]
fn an_owner_that_refuses_keeps_the_card() {
    let bus = PrivateBus::start();
    let (owner, priorities) = own_card_with(&bus, false);

    let reservation = reserve(&bus);

    assert!(!reservation.is_held());
    assert_eq!(*priorities.lock().unwrap(), [PRIORITY]);
    assert_eq!(
        bus.owner_of(NAME),
        owner.unique_name().map(|name| name.to_string())
    );
}

#[test]
fn a_card_whose_owner_vanishes_during_the_request_is_reserved() {
    let bus = PrivateBus::start();
    let _owner = own_card(&bus, FakeVanishingOwner, RequestNameFlags::DO_NOT_QUEUE);

    let reservation = reserve(&bus);

    assert!(reservation.is_held());
    assert_eq!(bus.owner_of(NAME), reservation.unique_name());
}

#[test]
fn an_owner_that_answers_with_an_error_keeps_the_card() {
    let bus = PrivateBus::start();
    let flags = RequestNameFlags::DO_NOT_QUEUE | RequestNameFlags::ALLOW_REPLACEMENT;
    let owner = own_card(&bus, FakeFailingOwner, flags);

    let reservation = reserve(&bus);

    assert!(!reservation.is_held());
    assert_eq!(
        bus.owner_of(NAME),
        owner.unique_name().map(|name| name.to_string())
    );
}

#[test]
fn a_reservation_that_outlives_the_wait_is_kept_by_its_holder() {
    let bus = PrivateBus::start();

    let reservation =
        DeviceReservation::acquire_on(Some(bus.address.clone()), CARD, "hw:3,0", Duration::ZERO);

    let deadline = std::time::Instant::now() + ACQUIRE_TIMEOUT;
    while !reservation.is_held() {
        assert!(std::time::Instant::now() < deadline, "never reserved");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(bus.owner_of(NAME), reservation.unique_name());
    drop(reservation);
    assert_eq!(bus.owner_of(NAME), None);
}

#[test]
fn a_reserved_card_is_not_released_to_others() {
    let bus = PrivateBus::start();
    let reservation = reserve(&bus);
    assert!(reservation.is_held());
    let requester = bus.connect();

    let is_released: bool = zbus::block_on(requester.call_method(
        Some(NAME),
        PATH,
        Some(INTERFACE),
        "RequestRelease",
        &(i32::MAX,),
    ))
    .and_then(|reply| reply.body().deserialize())
    .expect("release answer");

    assert!(!is_released);
}

#[test]
fn without_a_bus_nothing_is_reserved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let address = format!("unix:path={}", dir.path().join("missing").display());

    let reservation = DeviceReservation::acquire_on(Some(address), CARD, "hw:3,0", ACQUIRE_TIMEOUT);

    assert!(!reservation.is_held());
}

#[test]
fn a_device_maps_to_its_resolve_card_index() {
    let asound_dir = tempfile::tempdir().expect("tempdir");
    std::os::unix::fs::symlink("card2", asound_dir.path().join("sofhdadsp")).unwrap();
    std::os::unix::fs::symlink("card4", asound_dir.path().join("Audio")).unwrap();
    let cases = [
        ("hw:1,0", Some(1)),
        ("hw:1", Some(1)),
        ("front:2", Some(2)),
        ("plughw:7,3", Some(7)),
        ("hw:sofhdadsp,3", Some(2)),
        ("hw:CARD=Audio,DEV=0", Some(4)),
        ("hdmi:CARD=\"Audio\",DEV=1", Some(4)),
        ("hw:CARD=Missing,DEV=0", None),
        ("hw:CARD=../card1", None),
        ("file:FILE=/tmp/out.raw,FORMAT=raw", None),
        ("default", None),
        ("hw:", None),
    ];
    for (device, expected_index) in cases {
        assert_eq!(
            resolve_card_index(device, asound_dir.path()),
            expected_index,
            "{device}"
        );
    }
}

#[test]
fn a_busy_device_is_opened_again_until_it_frees_up() {
    let mut attempt_count = 0;
    let result = retry_while_busy(|| {
        attempt_count += 1;
        match attempt_count {
            1 | 2 => Err(alsa::Error::new("snd_pcm_open", libc::EBUSY)),
            _ => Ok(attempt_count),
        }
    });
    assert_eq!(result.ok(), Some(3));

    let mut attempt_count = 0;
    let result = retry_while_busy(|| {
        attempt_count += 1;
        Err::<(), _>(alsa::Error::new("snd_pcm_open", libc::ENOENT))
    });
    assert_eq!(result.map_err(|e| e.errno()), Err(libc::ENOENT));
    assert_eq!(attempt_count, 1);

    let mut attempt_count = 0;
    let result = retry_while_busy(|| {
        attempt_count += 1;
        Err::<(), _>(alsa::Error::new("snd_pcm_open", libc::EBUSY))
    });
    assert!(result.is_err());
    assert_eq!(attempt_count, BUSY_OPEN_ATTEMPTS);
}
