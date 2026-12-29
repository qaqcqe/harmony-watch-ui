use wui::text::{layout, rasterize, Align, Fonts, TextStyle, Weight};

fn fonts() -> Fonts {
    Fonts::from_bytes(include_bytes!("fonts/InterVariable.ttf").to_vec(), None).expect("font")
}

fn style(size: f32) -> TextStyle {
    TextStyle { size, ..TextStyle::default() }
}

#[test]
fn long_vietnamese_wraps_by_word_within_the_box() {
    let f = fonts();
    let t = "Ngày mai trời có mưa nhẹ vào buổi chiều, nhớ mang áo mưa khi đi làm về nhé";
    let l = layout(&f, t, &style(16.0), 170.0);
    assert!(l.lines.len() >= 3, "{} lines", l.lines.len());
    for line in &l.lines {
        assert!(line.width <= 170.0 + 0.01, "line {} wider than the box", line.width);
        assert!(!line.text.starts_with(' ') && !line.text.ends_with(' '), "{:?}", line.text);
    }
    let joined: Vec<&str> = l.lines.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(joined.join(" "), t);
}

#[test]
fn max_lines_cuts_and_adds_an_ellipsis() {
    let f = fonts();
    let t = "Ngày mai trời có mưa nhẹ vào buổi chiều, nhớ mang áo mưa khi đi làm về nhé";
    let l = layout(&f, t, &TextStyle { max_lines: 2, ..style(16.0) }, 170.0);
    assert_eq!(l.lines.len(), 2);
    assert!(l.lines[1].text.ends_with('…'), "{:?}", l.lines[1].text);
    // A word that does not fit is dropped whole, and the space before it stays: "… vào buổi …", not "… vào bu…".
    assert!(l.lines[1].text.ends_with(" …"), "{:?}", l.lines[1].text);
    assert!(l.lines[1].width <= 170.0 + 0.01);
    assert!(l.truncated);
}

#[test]
fn edges_empty_long_word_and_newline() {
    let f = fonts();
    let empty = layout(&f, "", &style(16.0), 100.0);
    assert_eq!(empty.lines.len(), 0);
    assert_eq!(empty.height, 0.0);
    let word = layout(&f, "Supercalifragilisticexpialidocious", &style(16.0), 60.0);
    assert!(word.lines.len() > 1);
    assert!(word.lines.iter().all(|l| l.width <= 60.0 + 0.01));
    let two = layout(&f, "một\nhai", &style(16.0), 200.0);
    assert_eq!(two.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["một", "hai"]);
}

#[test]
fn decomposed_vietnamese_is_composed_first() {
    let f = fonts();
    let nfd = "Vie\u{0302}\u{0323}t"; // "Việt" written with combining marks
    let l = layout(&f, nfd, &style(16.0), 200.0);
    assert_eq!(l.lines[0].text, "Việt");
}

#[test]
fn alignment_moves_glyphs_inside_the_box() {
    let f = fonts();
    let s = layout(&f, "ok", &TextStyle { align: Align::Start, ..style(16.0) }, 200.0);
    let c = layout(&f, "ok", &TextStyle { align: Align::Center, ..style(16.0) }, 200.0);
    assert!(s.glyphs[0].x < 1.0);
    let w = c.lines[0].width;
    assert!((c.glyphs[0].x - (200.0 - w) / 2.0).abs() < 0.5);
}

#[test]
fn heavier_weight_covers_more_pixels() {
    let f = fonts();
    let ink = |w: Weight| {
        let l = layout(&f, "A", &TextStyle { weight: w, ..style(20.0) }, 100.0);
        let g = &l.glyphs[0];
        let r = rasterize(&f, g.face, g.id, 40.0).expect("glyph");
        r.coverage.iter().map(|&v| v as u32).sum::<u32>()
    };
    assert!(ink(Weight::Bold) > ink(Weight::Regular) * 11 / 10);
}

#[test]
fn a_letter_size_is_an_em_as_on_every_ui_platform() {
    // Inter's capital H is 0.727 em tall: at 100 vp it is about 73 px, not the 63 a size taken as ascent − descent gives.
    let f = fonts();
    let l = layout(&f, "H", &style(100.0), 400.0);
    let g = &l.glyphs[0];
    let r = rasterize(&f, g.face, g.id, 100.0).expect("glyph");
    assert!((70..=76).contains(&r.height), "H is {} px tall", r.height);
}
