use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

pub(crate) struct PrivateBus {
    daemon: Child,
    pub(crate) address: String,
    _dir: tempfile::TempDir,
}

impl PrivateBus {
    pub(crate) fn start() -> Self {
        let dir = tempfile::tempdir().expect("bus directory");
        let config = dir.path().join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type>\
                 <listen>unix:dir={}</listen><auth>EXTERNAL</auth>\
                 <policy context=\"default\"><allow send_destination=\"*\"/>\
                 <allow receive_sender=\"*\"/><allow own=\"*\"/></policy></busconfig>",
                dir.path().display()
            ),
        )
        .expect("bus config");
        let daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--nopidfile", "--nosyslog", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon");
        let mut bus = Self {
            daemon,
            address: String::new(),
            _dir: dir,
        };
        let output = bus.daemon.stdout.take().expect("daemon output");
        BufReader::new(output)
            .read_line(&mut bus.address)
            .expect("bus address");
        bus.address = bus.address.trim().to_string();
        assert!(!bus.address.is_empty(), "dbus-daemon did not start");
        bus
    }

    pub(crate) fn connect(&self) -> zbus::Connection {
        zbus::block_on(zbus::connection::Builder::address(self.address.as_str()).build())
            .expect("private bus connection")
    }

    pub(crate) fn owner_of(&self, name: &str) -> Option<String> {
        let connection = self.connect();
        zbus::block_on(async {
            let proxy = zbus::fdo::DBusProxy::new(&connection).await.ok()?;
            let name = zbus::names::BusName::try_from(name).ok()?;
            proxy
                .get_name_owner(name)
                .await
                .ok()
                .map(|owner| owner.to_string())
        })
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}
