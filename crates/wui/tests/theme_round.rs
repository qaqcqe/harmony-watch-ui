use wui::geom::Color;
use wui::round::{usable_width, Screen};
use wui::theme::contrast;

#[test]
fn colours_parse_from_hex() {
    let c = Color::hex("#3D8BFF");
    assert_eq!(c.rgba8(), [0x3D, 0x8B, 0xFF, 0xFF]);
    // ArkUI's 8-digit form is ARGB.
    assert_eq!(Color::hex("#D6121418").rgba8(), [0x12, 0x14, 0x18, 0xD6]);
}

#[test]
fn contrast_matches_wcag() {
    let white = Color::hex("#FFFFFF");
    let black = Color::hex("#000000");
    assert!((contrast(white, black) - 21.0).abs() < 0.01);
    assert!((contrast(white, white) - 1.0).abs() < 0.01);
}

#[test]
fn the_inscribed_circle_bounds_each_row() {
    let s = Screen::round(233.0);
    assert!((usable_width(&s, 116.5) - 233.0).abs() < 0.01); // through the centre
    assert!(usable_width(&s, 0.0) < 0.5); // the top point
    assert_eq!(usable_width(&s, -1.0), 0.0); // off the screen
    assert_eq!(usable_width(&s, 234.0), 0.0);
    let y = 30.0;
    let r: f32 = 116.5;
    let want = 2.0 * (r * r - (y - r) * (y - r)).sqrt();
    assert!((usable_width(&s, y) - want).abs() < 0.01);
}
