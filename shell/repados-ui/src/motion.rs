// Fixed 30 Hz workload. No extra full-size backing surface.
use super::{Home, Status};
use repados_renderer::{Canvas, Display, sk::IntRect, solid};
use std::{
    io,
    time::{Duration, Instant},
};

fn percentile(sorted: &[Duration], p: usize) -> Duration {
    sorted[(sorted.len() * p).div_ceil(100) - 1]
}
fn report(name: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    eprintln!(
        "{name} ms P50/P95/P99: {:.3} {:.3} {:.3}",
        percentile(&times, 50).as_secs_f64() * 1000.,
        percentile(&times, 95).as_secs_f64() * 1000.,
        percentile(&times, 99).as_secs_f64() * 1000.
    );
}

// Move an illuminated reflection in a clear strip of lake above the tiles.
fn reflection(frame: &mut Canvas, base: &Canvas, i: usize) -> IntRect {
    let left = |step: usize| {
        (768. + 565. * (step as f32 * std::f32::consts::TAU / 90.).sin()).round() as i32
    };
    let (x, old) = (left(i), left(i.saturating_sub(1)));
    let r = IntRect::from_ltrb(x.min(old) - 62, 942, x.max(old) + 62, 1010).unwrap();
    frame.restore(base, r);
    for k in (1..=6).rev() {
        let w = k as f32 * 10.;
        frame.round(
            x as f32 - w,
            976. - w * 0.4,
            w * 2.,
            w * 0.8,
            w * 0.4,
            &solid(0xffbe82, 29),
        );
    }
    frame.round(x as f32 - 29., 973., 58., 6., 3., &solid(0xffefbf, 255));
    r
}
pub fn run(mut d: impl Display, n: usize, clock: bool) -> io::Result<()> {
    if d.size() != (1536, 2048) {
        return Err(io::Error::other("expected J81 portrait"));
    }
    let mut h = Home::new()?;
    let mut s = Status::sample(true);
    let initial = h.update(s.clone());
    d.present(&h.frame, &initial)?;
    let mut render = Vec::with_capacity(n);
    let mut present = Vec::with_capacity(n);
    let mut total = Vec::with_capacity(n);
    let mut missed = 0;
    let mut bytes = 0u64;
    let start = Instant::now();
    let budget = Duration::from_secs_f64(1. / 30.);
    let mut deadline = start + budget;
    for i in 0..n {
        let t = Instant::now();
        let r = if clock {
            // Synthetic minute ticks exercise the same damage path as live telemetry.
            let minute = (18 * 60 + 43 + i) % 1440;
            s.clock = format!("{:02}:{:02}", minute / 60, minute % 60);
            h.update(s.clone())[0]
        } else {
            reflection(&mut h.frame, &h.base, i)
        };
        let sent = Instant::now();
        d.present(&h.frame, &[r])?;
        let end = Instant::now();
        render.push(sent - t);
        present.push(end - sent);
        total.push(end - t);
        bytes += u64::from(r.width()) * u64::from(r.height()) * 4;
        if end > deadline {
            missed += 1;
            deadline = end
        } else {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()))
        }
        deadline += budget;
    }
    let elapsed = start.elapsed().as_secs_f64();
    eprintln!(
        "updates={n} rate={:.2}/s target=30 missed={missed} bytes/update={} (synthetic)",
        n as f64 / elapsed,
        bytes / n as u64
    );
    report("render", render);
    report("present", present);
    report("combined", total);
    // Always leave the live home screen after a successful run.
    h.update(Status::sample(false));
    if !clock {
        h.frame
            .restore(&h.base, IntRect::from_ltrb(0, 942, 1536, 1010).unwrap())
    }
    d.present(&h.frame, &[h.frame.bounds()])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank() {
        let v: Vec<_> = (1..=100).map(Duration::from_millis).collect();
        for p in [50, 95, 99] {
            assert_eq!(percentile(&v, p).as_millis(), p as u128)
        }
    }
    #[test]
    fn reflection_erases_previous_position() {
        let base = Canvas::new(1536, 1010).unwrap();
        let mut frame = base.clone();
        let mut replay = base.clone();
        for i in 0..95 {
            let r = reflection(&mut frame, &base, i);
            replay.restore(&frame, r);
        }
        let mut expected = base.clone();
        reflection(&mut expected, &base, 94);
        assert!(expected.0.data() == replay.0.data());
    }
}
