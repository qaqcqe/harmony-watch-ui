use wui::geom::Rect;
use wui::input::{Input, Regions};

fn list_regions() -> Regions {
    Regions { scroll: Some((1, Rect::new(0.0, 0.0, 233.0, 233.0), 600.0)), swipe_rows: vec![(7, Rect::new(10.0, 100.0, 210.0, 56.0), Input::SWIPE_OPEN)] }
}

#[test]
fn a_short_press_is_a_tap_and_a_long_move_is_not() {
    let mut i = Input::default();
    i.set_regions(Regions::default());
    i.down(100.0, 100.0, 0.0);
    i.moved(104.0, 103.0, 0.05);
    i.up(104.0, 103.0, 0.1);
    assert_eq!(i.take_taps(), vec![(104.0, 103.0)]);
    i.down(100.0, 100.0, 1.0);
    i.moved(100.0, 130.0, 1.05);
    i.up(100.0, 130.0, 1.1);
    assert!(i.take_taps().is_empty());
}

#[test]
fn dragging_scrolls_and_a_fling_keeps_going_then_stops() {
    let mut i = Input::default();
    i.set_regions(list_regions());
    i.down(116.0, 200.0, 0.0);
    i.moved(116.0, 150.0, 0.05);
    i.moved(116.0, 100.0, 0.1);
    assert!((i.scroll_offset(1) - 100.0).abs() < 0.01);
    i.up(116.0, 100.0, 0.1);
    assert!(i.needs_frame());
    let mut t = 0.1;
    while i.needs_frame() && t < 5.0 {
        t += 1.0 / 60.0;
        i.tick(t);
        i.drawn();
    }
    assert!(!i.needs_frame(), "still moving after 5 s");
    let end = i.scroll_offset(1);
    assert!(end > 100.0 && end <= 600.0 - 233.0 + 0.01, "{end}");
}

#[test]
fn overscroll_springs_back_to_the_edge() {
    let mut i = Input::default();
    i.set_regions(list_regions());
    i.down(116.0, 100.0, 0.0);
    i.moved(116.0, 200.0, 0.1); // pull down at the top
    assert!(i.scroll_offset(1) < 0.0);
    i.up(116.0, 200.0, 0.5);
    let mut t = 0.5;
    while i.needs_frame() && t < 5.0 {
        t += 1.0 / 60.0;
        i.tick(t);
        i.drawn();
    }
    assert!(i.scroll_offset(1).abs() < 0.5);
}

#[test]
fn the_crown_scrolls_like_the_app_did() {
    let mut i = Input::default();
    i.set_regions(list_regions());
    i.crown(-30.0, 0.0);
    let mut t = 0.0;
    while i.needs_frame() && t < 2.0 {
        t += 1.0 / 60.0;
        i.tick(t);
        i.drawn();
    }
    assert!((i.scroll_offset(1) - 60.0).abs() < 0.5, "{}", i.scroll_offset(1));
    i.crown(1000.0, t);
    while i.needs_frame() && t < 4.0 {
        t += 1.0 / 60.0;
        i.tick(t);
        i.drawn();
    }
    assert!(i.scroll_offset(1).abs() < 0.5, "clamped at the top: {}", i.scroll_offset(1));
}

#[test]
fn idle_input_needs_no_frame() {
    let mut i = Input::default();
    i.set_regions(list_regions());
    assert!(!i.needs_frame());
    i.tick(1.0);
    assert!(!i.needs_frame());
}

#[test]
fn swiping_a_row_left_reveals_its_action_and_vertical_drags_do_not() {
    let mut i = Input::default();
    i.set_regions(list_regions());
    i.down(150.0, 120.0, 0.0);
    i.moved(120.0, 122.0, 0.05);
    i.moved(70.0, 123.0, 0.1);
    i.up(70.0, 123.0, 0.15);
    let mut t = 0.15;
    while i.needs_frame() && t < 2.0 {
        t += 1.0 / 60.0;
        i.tick(t);
        i.drawn();
    }
    assert!((i.swipe_offset(7) + Input::SWIPE_OPEN).abs() < 0.5, "{}", i.swipe_offset(7));
    assert!(i.take_taps().is_empty());

    let mut j = Input::default();
    j.set_regions(list_regions());
    j.down(150.0, 120.0, 0.0);
    j.moved(148.0, 160.0, 0.1);
    j.up(148.0, 160.0, 0.2);
    assert_eq!(j.swipe_offset(7), 0.0);
}
