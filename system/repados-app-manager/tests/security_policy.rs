use repados_app_manager::{Manifest, Registry};
use repados_protocol::AppId;
use repados_security::SecurityPolicy;
use std::io::ErrorKind;

const VALID: &str = include_str!("../../../apps/manifests/org.repados.system.app");

#[test]
fn registered_application_has_security_policy() {
    let mut registry = Registry::new();

    registry.register(Manifest::parse(VALID).unwrap()).unwrap();

    let id = AppId::parse("org.repados.system").unwrap();
    let app = registry.get(&id).unwrap();

    let policy = SecurityPolicy::for_application(app.manifest().id().as_str()).unwrap();

    assert_eq!(policy.executable(), app.manifest().executable());

    assert_eq!(policy.identity().uid(), 20001);
    assert_eq!(policy.identity().gid(), 20001);
}

#[test]
fn unknown_identity_is_denied() {
    let mut registry = Registry::new();

    let source = VALID.replace("org.repados.system", "org.repados.unknown");

    let error = registry
        .register(Manifest::parse(&source).unwrap())
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(registry.is_empty());
}

#[test]
fn executable_substitution_is_denied() {
    let mut registry = Registry::new();

    let source = VALID.replace("/usr/bin/repados-system", "/usr/bin/repados-other");

    let error = registry
        .register(Manifest::parse(&source).unwrap())
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(registry.is_empty());
}

#[test]
fn network_escalation_is_denied() {
    let mut registry = Registry::new();
    let source = VALID.replace("telemetry", "network");

    let error = registry
        .register(Manifest::parse(&source).unwrap())
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(registry.is_empty());
}

#[test]
fn audio_escalation_is_denied() {
    let mut registry = Registry::new();
    let source = VALID.replace("telemetry", "audio");

    let error = registry
        .register(Manifest::parse(&source).unwrap())
        .unwrap_err();

    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(registry.is_empty());
}

#[test]
fn denied_registration_does_not_poison_registry() {
    let mut registry = Registry::new();
    let denied = VALID.replace("telemetry", "network");

    assert!(
        registry
            .register(Manifest::parse(&denied).unwrap())
            .is_err()
    );

    assert!(registry.register(Manifest::parse(VALID).unwrap()).is_ok());

    assert_eq!(registry.len(), 1);
}
