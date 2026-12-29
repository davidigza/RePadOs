use repados_protocol::{MessageKind as Kind, graphics::*};
use repados_renderer::{Canvas, Face, color, solid};
use std::io::{self, Write};

pub fn serve() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    send(&mut out, Kind::Hello, 1, SYSTEM)?;
    expect(&mut input, Kind::HelloAck, 1, SYSTEM)?;
    let telemetry = repados_protocol::Frame::read_from(&mut input)?;
    if telemetry.kind != Kind::Status || telemetry.request_id != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let fixture = Fixture::decode(&telemetry.payload)?;
    let start = std::time::Instant::now();
    let mut c = Canvas::new(1536, 2048)?;
    let font = Face::embedded(include_bytes!("../../../assets/fonts/Lato-Regular.ttf"))
        .map_err(io::Error::other)?;
    send(&mut out, Kind::Status, 1, READY)?;
    let mut detail = false;
    for id in 2..=MAX_REQUEST {
        match Request::read(&mut input, id)? {
            Request::Close => return send(&mut out, Kind::Stop, id, &[]),
            Request::Tap(x, y) if (208..1328).contains(&x) && (1620..1780).contains(&y) => {
                detail = !detail
            }
            _ => {}
        }
        c.0.fill(color(0x101b33, 255));
        let white = color(0xf4f8ff, 255);
        let blue = color(0x84dfec, 255);
        font.center(&mut c, "RePadOS    /    0.2.0 Alpha", 768., 202., 46., blue);
        font.center(&mut c, "Sistema", 768., 355., 104., white);
        let cpu = std::thread::available_parallelism()
            .map(|n| format!("{n} unidades disponibles"))
            .unwrap_or_else(|_| "Sin datos".into());
        let (battery, usb) = match &fixture {
            Some(f) => (
                format!("{} %   {} mA", f.percent, f.ua / 1000),
                format!(
                    "{}   {:.1} °C",
                    if f.configured {
                        "Configurado"
                    } else {
                        "Sin confirmar"
                    },
                    f.decic as f64 / 10.
                ),
            ),
            None => ("Sin datos".into(), "Sin datos".into()),
        };
        let uptime = format!("{} s", start.elapsed().as_secs());
        for (i, (k, v)) in [
            ("CPU", cpu.as_str()),
            ("Memoria", "Sin datos"),
            ("Pantalla", "1536 × 2048   RGBA"),
            ("Sesión activa", uptime.as_str()),
            ("Batería", battery.as_str()),
            ("USB y temperatura", usb.as_str()),
            ("Servicios", "Sistema activo"),
        ]
        .iter()
        .enumerate()
        {
            let y = 470. + i as f32 * 149.;
            c.round(110., y, 1316., 128., 28., &solid(0x1d3050, 255));
            font.center(&mut c, k, 432., y + 79., 44., blue);
            font.center(&mut c, v, 1024., y + 79., 42., white);
        }
        c.round(
            208.,
            1620.,
            1120.,
            160.,
            80.,
            &solid(if detail { 0x28645d } else { 0x375cbd }, 255),
        );
        font.center(
            &mut c,
            if detail {
                "Carga sin autorización · Solo lectura"
            } else {
                "Ver política de carga"
            },
            768.,
            1719.,
            50.,
            white,
        );
        font.center(
            &mut c,
            if fixture.is_some() {
                "Batería y USB   /   Archivo de prueba · Fase 33"
            } else {
                "Sesión local   /   Sin acceso al dispositivo"
            },
            768.,
            1910.,
            40.,
            blue,
        );
        send(&mut out, Kind::Status, id, SNAPSHOT)?;
        out.write_all(c.0.data())?;
        out.flush()?;
    }
    Err(io::ErrorKind::InvalidData.into())
}
