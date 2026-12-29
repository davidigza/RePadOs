use repados_compositor::*;
use repados_protocol::AppId;

fn compositor() -> Compositor {
    Compositor::new(1536, 2048).unwrap()
}

fn app(name: &str) -> AppId {
    AppId::parse(name).unwrap()
}

fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect {
    Rect::new(x, y, w, h).unwrap()
}

fn surface(c: &mut Compositor) -> SurfaceId {
    c.create_surface(app("org.repados.system"), rect(0, 0, 1536, 2048))
        .unwrap()
}

#[test]
fn rejects_empty_rectangle() {
    assert!(Rect::new(0, 0, 0, 100).is_none());
    assert!(Rect::new(0, 0, 100, 0).is_none());
}

#[test]
fn rejects_geometry_overflow() {
    assert!(Rect::new(u32::MAX, 0, 2, 1).is_none());
    assert!(Rect::new(0, u32::MAX, 1, 2).is_none());
}

#[test]
fn rectangle_intersection() {
    assert_eq!(
        rect(0, 0, 100, 100).intersection(rect(50, 50, 100, 100)),
        Some(rect(50, 50, 50, 50))
    );
}

#[test]
fn disjoint_rectangles() {
    assert_eq!(rect(0, 0, 10, 10).intersection(rect(20, 20, 10, 10)), None);
}

#[test]
fn rectangle_union() {
    assert_eq!(
        rect(0, 0, 10, 10).union(rect(20, 20, 10, 10)),
        rect(0, 0, 30, 30)
    );
}

#[test]
fn framebuffer_geometry() {
    let c = compositor();
    assert_eq!(c.display().area() * 4, 12_582_912);
}

#[test]
fn invalid_display_dimensions() {
    assert!(Compositor::new(0, 2048).is_err());
    assert!(Compositor::new(4097, 2048).is_err());
}

#[test]
fn starts_at_home() {
    let c = compositor();
    assert_eq!(c.focus(), Focus::Home);
    assert_eq!(c.route_input(100, 100), InputTarget::Home);
}

#[test]
fn creates_application_surface() {
    let mut c = compositor();
    let id = surface(&mut c);

    assert_eq!(c.surface_count(), 1);
    assert_eq!(
        c.surface(id).unwrap().owner().as_str(),
        "org.repados.system"
    );
}

#[test]
fn rejects_duplicate_surface() {
    let mut c = compositor();
    surface(&mut c);

    assert!(
        c.create_surface(app("org.repados.system"), rect(0, 0, 100, 100),)
            .is_err()
    );
}

#[test]
fn rejects_out_of_bounds_surface() {
    let mut c = compositor();

    assert!(
        c.create_surface(app("org.repados.system"), rect(1500, 2000, 100, 100),)
            .is_err()
    );
}

#[test]
fn surface_capacity_is_bounded() {
    let mut c = compositor();

    for i in 0..8 {
        c.create_surface(app(&format!("org.repados.app{i}")), rect(0, 0, 100, 100))
            .unwrap();
    }

    assert!(
        c.create_surface(app("org.repados.extra"), rect(0, 0, 100, 100),)
            .is_err()
    );

    assert_eq!(c.surface_count(), 8);
}

#[test]
fn active_surface_receives_input() {
    let mut c = compositor();
    let id = surface(&mut c);

    c.activate(id).unwrap();

    assert_eq!(c.focus(), Focus::Application(id));
    assert_eq!(c.route_input(100, 100), InputTarget::Application(id));
}

#[test]
fn only_focused_surface_receives_input() {
    let mut c = compositor();
    let first = surface(&mut c);

    let second = c
        .create_surface(app("org.repados.browser"), rect(0, 0, 1536, 2048))
        .unwrap();

    c.activate(first).unwrap();
    c.activate(second).unwrap();

    assert_eq!(c.route_input(100, 100), InputTarget::Application(second));
}

#[test]
fn ignores_input_outside_display() {
    let c = compositor();

    assert_eq!(c.route_input(1536, 2048), InputTarget::Ignored);
}

#[test]
fn ignores_input_outside_surface() {
    let mut c = compositor();

    let id = c
        .create_surface(app("org.repados.system"), rect(0, 0, 100, 100))
        .unwrap();

    c.activate(id).unwrap();

    assert_eq!(c.route_input(200, 200), InputTarget::Ignored);
}

#[test]
fn return_home_restores_focus() {
    let mut c = compositor();
    let id = surface(&mut c);

    c.activate(id).unwrap();
    c.return_home();

    assert_eq!(c.focus(), Focus::Home);
    assert_eq!(c.route_input(100, 100), InputTarget::Home);
}

#[test]
fn destroyed_surface_restores_home() {
    let mut c = compositor();
    let id = surface(&mut c);

    c.activate(id).unwrap();
    c.destroy_surface(id).unwrap();

    assert_eq!(c.focus(), Focus::Home);
    assert_eq!(c.surface_count(), 0);
}

#[test]
fn stale_surface_cannot_be_activated() {
    let mut c = compositor();
    let id = surface(&mut c);

    c.destroy_surface(id).unwrap();

    assert!(c.activate(id).is_err());
}

#[test]
fn surface_ids_are_not_reused() {
    let mut c = compositor();

    let first = surface(&mut c);
    c.destroy_surface(first).unwrap();

    let second = surface(&mut c);

    assert_ne!(first, second);
}

#[test]
fn initial_damage_covers_display() {
    let mut c = compositor();

    assert_eq!(c.take_damage(), Some(rect(0, 0, 1536, 2048)));

    assert_eq!(c.take_damage(), None);
}

#[test]
fn damage_is_clipped_to_display() {
    let mut c = compositor();
    c.take_damage();

    c.invalidate(rect(1500, 2000, 100, 100));

    assert_eq!(c.take_damage(), Some(rect(1500, 2000, 36, 48)));
}

#[test]
fn damage_regions_are_merged() {
    let mut c = compositor();
    c.take_damage();

    c.invalidate(rect(10, 10, 20, 20));
    c.invalidate(rect(20, 20, 20, 20));

    assert_eq!(c.take_damage(), Some(rect(10, 10, 30, 30)));
}

#[test]
fn inactive_surface_cannot_damage_display() {
    let mut c = compositor();
    let id = surface(&mut c);

    c.take_damage();

    c.invalidate_surface(id, rect(10, 10, 20, 20)).unwrap();

    assert_eq!(c.take_damage(), None);
}

#[test]
fn active_surface_damage_is_bounded() {
    let mut c = compositor();

    let id = c
        .create_surface(app("org.repados.system"), rect(0, 0, 100, 100))
        .unwrap();

    c.activate(id).unwrap();
    c.take_damage();

    c.invalidate_surface(id, rect(90, 90, 50, 50)).unwrap();

    assert_eq!(c.take_damage(), Some(rect(90, 90, 10, 10)));
}
