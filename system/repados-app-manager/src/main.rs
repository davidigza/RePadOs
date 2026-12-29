use repados_app_manager::{Manifest, Registry};
use std::io;

const SYSTEM_MANIFEST: &str = include_str!("../../../apps/manifests/org.repados.system.app");

fn main() -> io::Result<()> {
    let mut registry = Registry::new();

    registry.register(Manifest::parse(SYSTEM_MANIFEST)?)?;

    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode == "--list" => {
            for app in registry.list() {
                let m = app.manifest();

                println!(
                    "{} | {} | {} | {:?}",
                    m.id().as_str(),
                    m.name(),
                    m.version(),
                    app.state()
                );

                println!("  executable={}", m.executable());
                println!("  capabilities={:?}", m.capabilities());
            }

            Ok(())
        }
        [mode] if mode == "--self-test" => {
            assert_eq!(registry.len(), 1);
            println!("REGISTRY_SELF_TEST_OK");
            Ok(())
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use --list or --self-test",
        )),
    }
}
