use repados_renderer::{sk::*, *};
fn poly(c: &mut Canvas, points: &[(f32, f32)], p: &Paint) {
    let mut b = PathBuilder::new();
    b.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        b.line_to(x, y)
    }
    b.close();
    c.fill(&b.finish().unwrap(), p)
}
fn line(c: &mut Canvas, pts: &[(f32, f32)], w: f32, p: &Paint) {
    let mut b = PathBuilder::new();
    b.move_to(pts[0].0, pts[0].1);
    for &(x, y) in &pts[1..] {
        b.line_to(x, y)
    }
    c.stroke(&b.finish().unwrap(), w, p)
}
pub fn landscape(c: &mut Canvas) {
    c.rect(
        0.,
        0.,
        1536.,
        2048.,
        &gradient(
            0.,
            900.,
            &[
                (0., 0x101b47),
                (0.44, 0x535698),
                (0.71, 0xe68c9e),
                (0.89, 0xffbb87),
                (1., 0xffdf98),
            ],
        ),
    );
    let mut seed = 423u32;
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for _ in 0..165 {
        c.circle(
            rand() * 1536.,
            rand() * 535.,
            rand() * 1.8 + 0.5,
            &solid(0xfffaf1, (rand() * 130.) as u8),
        )
    }
    for i in (1..=34).rev() {
        c.circle(1110., 688., 85. + i as f32 * 9., &solid(0xffb358, 5))
    }
    c.circle(1110., 688., 87., &solid(0xffefb8, 255));
    // Broken ridgelines with a deterministic silhouette.
    for (k, heights) in [
        [
            615, 662, 604, 705, 651, 742, 682, 731, 780, 739, 678, 701, 606,
        ],
        [
            531, 579, 663, 626, 731, 707, 771, 794, 830, 774, 754, 689, 645,
        ],
        [
            649, 704, 746, 761, 833, 821, 857, 869, 875, 826, 793, 740, 725,
        ],
        [
            715, 756, 834, 849, 874, 903, 912, 900, 888, 857, 832, 788, 748,
        ],
    ]
    .iter()
    .enumerate()
    {
        let mut pts = vec![(0., 975.)];
        for x in 0..=1536 {
            let j = (x / 128).min(11);
            let t = (x % 128) as f32 / 128.;
            let y = if x == 1536 {
                heights[12] as f32
            } else {
                heights[j] as f32 * (1. - t) + heights[j + 1] as f32 * t
            };
            let u = x as f32;
            pts.push((
                u,
                y + (u * 0.072).sin() * 4. + (u * 0.21).cos() * 2. + rand() * 3.,
            ));
        }
        pts.push((1536., 975.));
        poly(
            c,
            &pts,
            &solid([0x945382, 0x634476, 0x403766, 0x242955][k], 255),
        );
    }
    c.rect(
        0.,
        928.,
        1536.,
        1120.,
        &gradient(
            928.,
            2048.,
            &[
                (0., 0x60456f),
                (0.12, 0x353461),
                (0.46, 0x1d254e),
                (1., 0x090f29),
            ],
        ),
    );
    for _ in 0..440 {
        let y = rand().powi(3) * 730.;
        c.round(
            rand() * 1550. - 35.,
            928. + y,
            rand() * 108.,
            rand() * 3. + 1.,
            2.,
            &solid(0xf2bded, (rand() * 32.) as u8),
        );
    }
    for _ in 0..70 {
        let y = rand().powi(2) * 110.;
        c.round(
            1100. + (rand() - 0.5) * (270. - y),
            928. + y,
            rand() * 100.,
            2.,
            1.,
            &solid(0xffbd9c, (rand() * 85.) as u8),
        );
    }
    for side in [0., 1536.] {
        let sign = if side == 0. { 1. } else { -1. };
        for i in 0..110 {
            let x = i as f32 * 4.;
            let y = 1670. + x * 0.74 + side * 0.032;
            let h = (rand() * 220. + 45.) * (1. - x / 500.);
            let a = side + sign * x;
            let ink = solid(0x080f26, 255);
            c.rect(a - 3., y, 7., 2050. - y, &ink);
            for tier in 0..5 {
                let b = y - h + tier as f32 * h * 0.19;
                let r = h * (0.075 + tier as f32 * 0.026);
                poly(
                    c,
                    &[(a, b), (a - r, b + 0.46 * h), (a + r, b + 0.46 * h)],
                    &ink,
                );
            }
        }
    }
}
pub const NAMES: [&str; 8] = [
    "Browser", "Photos", "Music", "Files", "Cinema", "Notes", "Terminal", "Settings",
];
pub fn icon(c: &mut Canvas, i: usize, x: f32, y: f32) {
    let (a, b) = [
        (0x52e9ff, 0x1964eb),
        (0xff977e, 0xe64070),
        (0xfb72b8, 0x9937da),
        (0x7dcbff, 0x3363da),
        (0xbc8bff, 0x6246d9),
        (0xffda73, 0xf28732),
        (0x394765, 0x11182c),
        (0xadbed8, 0x566785),
    ][i];
    for j in 1..=8 {
        let d = j as f32 * 2.;
        c.round(
            x - 103. - d,
            y - 92. - d,
            206. + 2. * d,
            206. + 2. * d,
            51. + d,
            &solid(0x060923, 10),
        )
    }
    c.round(
        x - 106.,
        y - 106.,
        212.,
        212.,
        51.,
        &gradient(y - 106., y + 106., &[(0., a), (1., b)]),
    );
    c.round(x - 105., y - 105., 210., 210., 50., &solid(0xffffff, 9));
    let w = solid(0xffffff, 255);
    match i {
        0 => {
            c.stroke(&PathBuilder::from_circle(x, y, 65.).unwrap(), 9., &w);
            poly(
                c,
                &[(x + 43., y - 44.), (x + 15., y + 15.), (x - 15., y - 15.)],
                &solid(0xff5655, 255),
            );
            poly(
                c,
                &[(x - 43., y + 44.), (x + 15., y + 15.), (x - 15., y - 15.)],
                &w,
            );
            c.circle(x, y, 7., &solid(0x244882, 255));
        }
        1 => {
            for j in 0..8 {
                let t = j as f32 * std::f32::consts::FRAC_PI_4;
                c.circle(
                    x + 45. * t.cos(),
                    y + 45. * t.sin(),
                    29.,
                    &solid(0xfffbea, 193),
                );
            }
            c.circle(x, y, 27., &solid(0xffbd47, 255));
        }
        2 => {
            for (dx, dy) in [(-32., 40.), (44., 24.)] {
                c.circle(x + dx - 16., y + dy, 22., &w);
                c.round(x + dx - 9., y + dy - 90., 15., 92., 6., &w);
            }
            poly(
                c,
                &[
                    (x - 41., y - 50.),
                    (x + 50., y - 70.),
                    (x + 50., y - 40.),
                    (x - 41., y - 20.),
                ],
                &w,
            );
        }
        3 => {
            c.round(x - 70., y - 52., 64., 41., 10., &w);
            c.round(x - 70., y - 37., 140., 90., 13., &solid(0xcbeaff, 255));
            c.round(x - 70., y - 20., 140., 77., 13., &w);
        }
        4 => {
            c.stroke(&PathBuilder::from_circle(x, y, 65.).unwrap(), 9., &w);
            poly(
                c,
                &[(x - 19., y - 35.), (x + 37., y), (x - 19., y + 35.)],
                &w,
            );
        }
        5 => {
            c.round(x - 53., y - 66., 106., 132., 12., &w);
            for j in 0..4 {
                c.round(
                    x - 35.,
                    y - 36. + j as f32 * 24.,
                    if j == 3 { 42. } else { 70. },
                    9.,
                    4.,
                    &solid(b, 210),
                )
            }
        }
        6 => {
            line(
                c,
                &[(x - 53., y - 39.), (x - 11., y), (x - 53., y + 39.)],
                14.,
                &solid(0x81ffda, 255),
            );
            line(c, &[(x + 6., y + 39.), (x + 58., y + 39.)], 13., &w)
        }
        _ => {
            for j in 0..3 {
                let v = y - 46. + j as f32 * 46.;
                let u = x + [-22., 25., -9.][j];
                line(c, &[(x - 58., v), (x + 58., v)], 9., &w);
                c.circle(u, v, 19., &w);
                c.circle(u, v, 10., &solid(b, 255))
            }
        }
    }
}
