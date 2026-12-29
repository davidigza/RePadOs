use repados_app_manager::{Capability, Manifest, Registry};
use repados_protocol::{AppId, AppState};

const VALID: &str = include_str!("../../../apps/manifests/org.repados.system.app");

fn registry() -> Registry {
    let mut r = Registry::new();
    r.register(Manifest::parse(VALID).unwrap()).unwrap();
    r
}

#[test]
fn valid_manifest() {
    let m = Manifest::parse(VALID).unwrap();

    assert_eq!(m.id().as_str(), "org.repados.system");
    assert_eq!(m.name(), "Sistema");
    assert_eq!(m.version(), "0.1.0");
    assert_eq!(m.executable(), "/usr/bin/repados-system");
    assert!(m.capabilities().contains(&Capability::Display));
}

#[test]
fn rejects_missing_field() {
    assert!(Manifest::parse(&VALID.replace("version=0.1.0", "")).is_err());
}

#[test]
fn rejects_duplicate_field() {
    assert!(Manifest::parse(&format!("{VALID}\nname=Duplicate")).is_err());
}

#[test]
fn rejects_unknown_field() {
    assert!(Manifest::parse(&format!("{VALID}\nroot=true")).is_err());
}

#[test]
fn rejects_invalid_version() {
    assert!(Manifest::parse(&VALID.replace("0.1.0", "latest")).is_err());
}

#[test]
fn rejects_oversized_manifest() {
    assert!(Manifest::parse(&"a".repeat(4097)).is_err());
}

#[test]
fn rejects_invalid_executables() {
    for path in [
        "/bin/sh",
        "/usr/bin/repados-../sh",
        "/usr/bin/repados-system;sh",
        "/usr/bin/repados-system --root",
        "/tmp/repados-system",
        "repados-system",
        "/usr/bin/repados-system/other",
    ] {
        let source = VALID.replace("/usr/bin/repados-system", path);

        assert!(Manifest::parse(&source).is_err(), "{path}");
    }
}

#[test]
fn rejects_unknown_capability() {
    assert!(Manifest::parse(&VALID.replace("telemetry", "root")).is_err());
}

#[test]
fn rejects_duplicate_capability() {
    assert!(Manifest::parse(&VALID.replace("telemetry", "display")).is_err());
}

#[test]
fn input_requires_display() {
    assert!(Manifest::parse(&VALID.replace("display,input,telemetry", "input")).is_err());
}

#[test]
fn registers_system_app() {
    let r = registry();
    assert_eq!(r.len(), 1);
    assert!(!r.is_empty());
    assert_eq!(r.list().count(), 1);
}

#[test]
fn rejects_duplicate_app() {
    let mut r = registry();

    assert!(r.register(Manifest::parse(VALID).unwrap()).is_err());

    assert_eq!(r.len(), 1);
}

#[test]
fn rejects_unauthorized_app() {
    let mut r = Registry::new();

    let source = VALID.replace("org.repados.system", "org.repados.unknown");

    assert!(r.register(Manifest::parse(&source).unwrap()).is_err());

    assert!(r.is_empty());
}

#[test]
fn rejects_executable_substitution() {
    let mut r = Registry::new();

    let source = VALID.replace("/usr/bin/repados-system", "/usr/bin/repados-power");

    assert!(r.register(Manifest::parse(&source).unwrap()).is_err());
}

#[test]
fn rejects_privilege_escalation() {
    let mut r = Registry::new();

    for capability in ["network", "audio"] {
        let source = VALID.replace("telemetry", capability);

        assert!(r.register(Manifest::parse(&source).unwrap()).is_err());
    }
}

#[test]
fn lifecycle_roundtrip() {
    let mut r = registry();
    let id = AppId::parse("org.repados.system").unwrap();

    for state in [
        AppState::Starting,
        AppState::Running,
        AppState::Background,
        AppState::Running,
        AppState::Stopping,
        AppState::Stopped,
        AppState::Starting,
        AppState::Failed,
    ] {
        r.transition(&id, state).unwrap();
        assert_eq!(r.get(&id).unwrap().state(), state);
    }
}

#[test]
fn invalid_transition_preserves_state() {
    let mut r = registry();
    let id = AppId::parse("org.repados.system").unwrap();

    assert!(r.transition(&id, AppState::Running).is_err());

    assert_eq!(r.get(&id).unwrap().state(), AppState::Registered);
}

#[test]
fn unknown_app_cannot_transition() {
    let mut r = registry();
    let id = AppId::parse("org.repados.unknown").unwrap();

    assert!(r.transition(&id, AppState::Starting).is_err());
}
