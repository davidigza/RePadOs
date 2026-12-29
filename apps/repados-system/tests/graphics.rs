#![forbid(unsafe_code)]
use repados_app_manager::{Manifest, Registry};
use repados_compositor::{Compositor, pixels::Snapshots};
use repados_protocol::{AppId, AppState, MessageKind as Kind, deadline::Deadline, graphics::*};
use repados_renderer::{Canvas, Display, Preview};
use repados_ui::launcher::OfflineHome;
use std::{
    io::{self, Read},
    os::{
        fd::OwnedFd,
        unix::{net::UnixStream, process::CommandExt},
    },
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Guard(Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn spawn() -> io::Result<(Guard, Deadline)> {
    let (parent, child) = UnixStream::pair()?;
    let socket = Deadline::new(parent, Duration::from_secs(8))?;
    let proc = Command::new(env!("CARGO_BIN_EXE_repados-system"))
        .env_clear()
        .process_group(0)
        .arg("--graphics-v1")
        .stdin(OwnedFd::from(child.try_clone()?))
        .stdout(OwnedFd::from(child))
        .stderr(Stdio::null())
        .spawn()?;
    Ok((Guard(proc), socket))
}
fn run(
    c: &mut Compositor,
    kill: bool,
    token: u64,
    registry: &mut Registry,
    app: &AppId,
) -> io::Result<()> {
    let start = Instant::now();
    let (mut child, mut sock) = spawn()?;
    expect(&mut sock, Kind::Hello, 1, SYSTEM)?;
    send(&mut sock, Kind::HelloAck, 1, SYSTEM)?;
    let mut history = repados_power::History::default();
    let sample =
        repados_power::Sample::read(std::path::Path::new("../../tests/fixtures/phase33"), 0);
    history.observe(sample, 0);
    let data = history
        .recent(if token == 1 { 1 } else { 4000 })
        .and_then(|(s, _)| {
            let b = s.battery.ok()?;
            Some(
                Fixture {
                    percent: b.percent,
                    decic: b.decic,
                    ua: b.ua,
                    configured: s.usb == repados_power::Usb::Configured,
                    limit_ua: s.charger.ok()?.limit_ua,
                }
                .encode(),
            )
        })
        .unwrap_or_default();
    assert_eq!(data.is_empty(), token != 1);
    send(&mut sock, Kind::Status, 1, &data)?;
    expect(&mut sock, Kind::Status, 1, READY)?;
    registry.transition(app, AppState::Running)?;
    eprintln!("ready_us={}", start.elapsed().as_micros());
    let bounds = c.display();
    let id = c.create_surface(AppId::parse("org.repados.system")?, bounds)?;
    c.activate(id)?;
    let mut stream = Snapshots::new(id);
    let mut bytes = vec![0; 1536 * 2048 * 4];
    let mut canvas = Canvas::new(1536, 2048)?;
    for seq in 2..=3 {
        let req = if seq == 2 {
            Request::Draw
        } else {
            assert_eq!(c.press(token, 768, 1700), Some(id));
            let (dest, x, y) = c.release(token, 768, 1700).unwrap();
            assert_eq!(dest, id);
            Request::Tap(x, y)
        };
        let t = Instant::now();
        req.write(&mut sock, seq)?;
        expect(&mut sock, Kind::Status, seq, SNAPSHOT)?;
        sock.read_exact(&mut bytes)?;
        let received = t.elapsed();
        stream.commit(c, seq - 1, &bytes, canvas.0.data_mut(), bounds)?;
        assert_eq!(c.take_damage(), Some(bounds));
        assert_eq!(&canvas.0.data()[..4], &[16, 27, 51, 255]);
        let i = (1700 * 1536 + 300) * 4;
        assert_eq!(
            &canvas.0.data()[i..i + 4],
            if seq == 2 {
                &[55, 92, 189, 255]
            } else {
                &[40, 100, 93, 255]
            }
        );
        eprintln!(
            "draw_and_ipc_us={} composite_us={}",
            received.as_micros(),
            (t.elapsed() - received).as_micros()
        );
        if token == 1 && seq == 2 {
            let mut d =
                Preview(std::env::temp_dir().join(format!("repados-{}.png", std::process::id())));
            if let Some(dir) = std::env::var_os("REPADOS_PREVIEW") {
                d.0 = std::path::PathBuf::from(dir).join("system.png");
            }
            d.present(&canvas, &[canvas.bounds()])?;
            assert_eq!(
                repados_renderer::sk::Pixmap::load_png(&d.0).unwrap().data(),
                canvas.0.data()
            );
            if std::env::var_os("REPADOS_PREVIEW").is_none() {
                std::fs::remove_file(d.0)?;
            }
        }
        if kill {
            child.0.kill()?;
            return expect(&mut sock, Kind::Status, 3, SNAPSHOT);
        }
    }
    registry.transition(app, AppState::Stopping)?;
    Request::Close.write(&mut sock, 4)?;
    expect(&mut sock, Kind::Stop, 4, &[])?;
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(status) = child.0.try_wait()? {
            assert!(status.success());
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(io::ErrorKind::TimedOut.into())
}
struct Sink;
impl Display for Sink {
    fn size(&self) -> (u32, u32) {
        (1536, 2048)
    }
    fn present(&mut self, c: &Canvas, _: &[repados_renderer::sk::IntRect]) -> io::Result<()> {
        assert_eq!(c.0.width(), 1536);
        Ok(())
    }
}
#[test]
fn lifecycle() -> io::Result<()> {
    let mut home = OfflineHome::new_preview()?;
    let mut registry = Registry::new();
    let manifest = Manifest::parse(include_str!("../../manifests/org.repados.system.app"))?;
    let app = manifest.id().clone();
    registry.register(manifest)?;
    let mut c = Compositor::new(1536, 2048)?;
    for i in 0..4 {
        let start = Instant::now();
        assert!(home.tap(1299, 1518));
        registry.transition(&app, AppState::Starting)?;
        let failed = i == 1;
        let result = run(&mut c, failed, i + 1, &mut registry, &app);
        if let repados_compositor::Focus::Application(id) = c.focus() {
            c.destroy_surface(id)?;
        }
        c.return_home();
        home.return_home(&mut Sink)?;
        assert_eq!(c.surface_count(), 0);
        if failed {
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
            registry.transition(&app, AppState::Failed)?;
        } else {
            result?;

            registry.transition(&app, AppState::Stopped)?;
        }
        eprintln!("cycle_us={}", start.elapsed().as_micros());
    }
    Ok(())
}
#[test]
fn wrong_role() -> io::Result<()> {
    let (_child, mut sock) = spawn()?;
    expect(&mut sock, Kind::Hello, 1, SYSTEM)?;
    send(&mut sock, Kind::Launch, 1, SYSTEM)?;
    assert_eq!(sock.read(&mut [0])?, 0);
    Ok(())
}

#[test]
fn malformed_observation_never_reaches_ready() -> io::Result<()> {
    let (_child, mut sock) = spawn()?;
    expect(&mut sock, Kind::Hello, 1, SYSTEM)?;
    send(&mut sock, Kind::HelloAck, 1, SYSTEM)?;
    send(&mut sock, Kind::Status, 1, &[255; 14])?;
    assert_eq!(sock.read(&mut [0])?, 0);
    Ok(())
}

#[test]
fn stalled_receiver_and_partial_request_are_reaped() -> io::Result<()> {
    use std::io::Write;
    for stalled in [false, true] {
        let (mut child, mut sock) = spawn()?;
        expect(&mut sock, Kind::Hello, 1, SYSTEM)?;
        send(&mut sock, Kind::HelloAck, 1, SYSTEM)?;
        send(&mut sock, Kind::Status, 1, &[])?;
        expect(&mut sock, Kind::Status, 1, READY)?;
        if stalled {
            Request::Draw.write(&mut sock, 2)?;
            expect(&mut sock, Kind::Status, 2, SNAPSHOT)?;
        } else {
            sock.write_all(b"RP")?;
        }
        drop(sock);
        let expiry = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = child.0.try_wait()? {
                assert!(!status.success());
                break;
            }
            if Instant::now() >= expiry {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}

#[test]
fn backpressure_exhausts_write_budget() -> io::Result<()> {
    use std::io::Write;
    let (parent, _unread) = UnixStream::pair()?;
    let mut socket = Deadline::new(parent, Duration::from_millis(100))?;
    let error = socket.write_all(&vec![0; 1536 * 2048 * 4]).unwrap_err();
    assert!(matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ));
    Ok(())
}
