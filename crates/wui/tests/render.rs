use wui::geom::{Color, Rect};
use wui::render::Headless;
use wui::scene::Scene;
use wui::text::{layout, Fonts, TextStyle};

fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (*x as i32 - *y as i32).abs() <= 2)
}

#[test]
fn rounded_rect_has_clear_corners_and_a_solid_middle() {
    let mut h = Headless::new((200, 120), 2.0).expect("gpu");
    let fonts = Fonts::from_bytes(include_bytes!("fonts/InterVariable.ttf").to_vec(), None).unwrap();
    let mut s = Scene::new(Color::BLACK);
    s.rect(Rect::new(0.0, 0.0, 100.0, 56.0), Color::hex("#1C1D24"), 28.0);
    let img = h.render(&fonts, &s);
    assert!(close(px(&img, 200, 100, 56), Color::hex("#1C1D24").rgba8()), "{:?}", px(&img, 200, 100, 56));
    assert!(close(px(&img, 200, 1, 1), [0, 0, 0, 255]), "{:?}", px(&img, 200, 1, 1));
}

#[test]
fn text_and_arcs_put_ink_where_expected() {
    let mut h = Headless::new((200, 200), 2.0).expect("gpu");
    let fonts = Fonts::from_bytes(include_bytes!("fonts/InterVariable.ttf").to_vec(), None).unwrap();
    let mut s = Scene::new(Color::BLACK);
    let l = layout(&fonts, "Việt", &TextStyle::default(), 100.0);
    s.text(&l, (0.0, 0.0), Color::WHITE);
    s.prims.push(wui::scene::Prim::Arc { center: (50.0, 70.0), radius: 20.0, width: 4.0, start: 0.0, sweep: std::f32::consts::PI, color: Color::WHITE });
    let img = h.render(&fonts, &s);
    let ink_top: u32 = (0..40).flat_map(|y| (0..200).map(move |x| (x, y))).map(|(x, y)| px(&img, 200, x, y)[0] as u32).sum();
    assert!(ink_top > 10_000, "text drew {ink_top}");
    // Right half of the ring is drawn (clockwise from 12 o'clock for half a turn), the left half is not.
    assert!(px(&img, 200, 138, 140)[0] > 200, "right {:?}", px(&img, 200, 138, 140));
    assert!(px(&img, 200, 62, 140)[0] < 30, "left {:?}", px(&img, 200, 62, 140));
}
