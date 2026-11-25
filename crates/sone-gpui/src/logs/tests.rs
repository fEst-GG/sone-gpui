use flexi_logger::LogSpecification;
use log::Level;

use super::redaction::redact_urls;
use super::{LogSettings, DEFAULT_SPEC};

#[test]
fn a_url_loses_its_query_fragment_and_credentials() {
    assert_eq!(
        redact_urls("GET https://cdn.example/a/b.flac?token=SECRET&x=1 failed (see https://u:p@host/x#frag), done"),
        "GET https://cdn.example/a/b.flac?… failed (see https://host/x?…), done"
    );
    assert_eq!(redact_urls("no links here"), "no links here");
    assert_eq!(
        redact_urls("https://plain.example/path"),
        "https://plain.example/path"
    );
}

#[test]
fn the_toggle_defaults_to_on_and_follows_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let settings = LogSettings::new(dir.path());
    assert!(settings.is_enabled());

    settings.set_enabled(false).unwrap();
    assert!(!settings.is_enabled());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("logging.toggle")).unwrap(),
        "false"
    );

    settings.set_enabled(true).unwrap();
    assert!(settings.is_enabled());
}

#[test]
fn the_log_directory_is_created_on_demand() {
    let dir = tempfile::tempdir().unwrap();
    let settings = LogSettings::new(dir.path());

    let directory = settings.prepare_directory().unwrap();

    assert_eq!(directory, dir.path().join("logs"));
    assert!(directory.is_dir());
}

#[test]
fn every_bus_call_does_not_fill_the_log() {
    let spec = LogSpecification::parse(DEFAULT_SPEC).unwrap();

    assert!(!spec.enabled(Level::Info, "zbus::object_server"));
    assert!(spec.enabled(Level::Warn, "zbus::object_server"));
    assert!(spec.enabled(Level::Info, "sone_services::mpris"));
}
