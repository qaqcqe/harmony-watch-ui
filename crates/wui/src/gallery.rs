//! Every component on a page of its own, with made-up data, for screenshots on the device and image tests.

use crate::components::{chip, edge_button, icon_button, list_row, pill_button, progress_ring, spinner, two_tabs, RowSpec};
use crate::geom::{Color, Rect};
use crate::text::{Align, TextStyle, Weight};
use crate::ui::{Icon, Ui};

/// Symbol code points the gallery shows (HarmonyOS symbol font); missing glyphs draw nothing.
pub mod sym {
    pub const MIC: u32 = 0xF0315;
    pub const GIFT: u32 = 0xF0285;
    pub const STAR: u32 = 0xF0009;
    pub const COMPUTER: u32 = 0xF082E;
    pub const WIFI_SLASH: u32 = 0xF0691;
    pub const XMARK: u32 = 0xF0056;
}

pub const PAGES: [&str; 4] = ["buttons", "rows", "tabs", "feedback"];

pub fn draw(ui: &mut Ui, page: &str) {
    match page {
        "buttons" => buttons(ui),
        "rows" => rows(ui),
        "tabs" => tabs(ui),
        _ => feedback(ui),
    }
}

fn title(ui: &mut Ui, text: &str, y: f32) {
    let st = TextStyle { size: ui.theme.text.label, weight: Weight::Medium, color: ui.theme.colors.muted, ..TextStyle::default() };
    let side = ui.screen.side;
    ui.text(text, &st, 0.0, y, side);
}

fn buttons(ui: &mut Ui) {
    title(ui, "Buttons", 22.0);
    let c = ui.theme.colors.clone();
    if icon_button(ui, (70.0, 80.0), 44.0, Icon::Symbol(sym::MIC), c.primary, Some("Nói")) {
        ui.emit("gallery.mic");
    }
    icon_button(ui, (116.5, 80.0), 44.0, Icon::Symbol(sym::XMARK), c.card, Some("Huỷ"));
    icon_button(ui, (163.0, 80.0), 44.0, Icon::Symbol(sym::WIFI_SLASH), c.danger, Some("Lỗi"));
    pill_button(ui, Rect::new(46.5, 130.0, 140.0, 40.0), "Lưu ghi chú", c.success);
    edge_button(ui, "Thử lại", c.primary);
}

fn rows(ui: &mut Ui) {
    let c = ui.theme.colors.clone();
    let view = Rect::new(0.0, 0.0, ui.screen.side, ui.screen.side);
    let off = ui.begin_scroll(1, view);
    let mut y = 52.0 - off;
    title(ui, "Rows", 22.0 - off);
    let specs = [
        RowSpec { icon: Some(Icon::Symbol(sym::MIC)), icon_fill: c.primary, label: "Hỏi trợ lý", ..RowSpec::default() },
        RowSpec { icon: Some(Icon::Symbol(sym::GIFT)), icon_fill: Color::hex("#F0436A"), label: "Sinh nhật mẹ", sub: "còn 3 ngày", ..RowSpec::default() },
        RowSpec { icon: Some(Icon::Symbol(sym::COMPUTER)), icon_fill: Color::hex("#5B6BFF"), label: "Một tiêu đề rất dài để xem hàng xuống dòng và cắt bằng dấu ba chấm", ..RowSpec::default() },
        RowSpec { icon: Some(Icon::Symbol(sym::STAR)), icon_fill: Color::hex("#C28417"), label: "Vuốt trái để xoá", ..RowSpec::default() },
    ];
    for (i, s) in specs.iter().enumerate() {
        let actions = [(Icon::Symbol(sym::STAR), c.primary), (Icon::Symbol(sym::XMARK), c.danger)];
        let swipe = if i == 3 { Some((40, &actions[..])) } else { None };
        let (r, action) = list_row(ui, y, s, swipe);
        if r.tapped {
            ui.emit(format!("gallery.row:{i}"));
        }
        if let Some(a) = action {
            ui.emit(format!("gallery.action:{a}"));
        }
        y += r.height + ui.theme.metrics.row_gap;
    }
    let content = y + off + (ui.screen.side - ui.theme.metrics.row_height) / 2.0;
    ui.end_scroll(1, view, content);
    crate::components::arc_scrollbar(ui, 1, off, content, view.h);
}

fn tabs(ui: &mut Ui) {
    title(ui, "Tabs", 60.0);
    if let Some(i) = two_tabs(ui, 16.0, [(Icon::Symbol(sym::STAR), "Ghi chú"), (Icon::Symbol(sym::GIFT), "Lời nhắc")], 0) {
        ui.emit(format!("gallery.tab:{i}"));
    }
    let st = TextStyle { size: ui.theme.text.body, color: ui.theme.colors.foreground, align: Align::Center, ..TextStyle::default() };
    ui.text("Chạm tab kia để đổi", &st, 30.0, 110.0, 173.0);
}

fn feedback(ui: &mut Ui) {
    let c = ui.theme.colors.clone();
    title(ui, "Feedback", 22.0);
    progress_ring(ui, (70.0, 95.0), 60.0, 5.0, 0.4, c.danger);
    spinner(ui, (163.0, 95.0), 52.0, c.primary);
    chip(ui, 150.0, "Đã lưu ghi chú", c.raised);
}
