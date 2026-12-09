//! Draws a server's files as a grid of folder and file icons.
//!
//! Double-click opens a folder. Right-click offers Open and Download.

use std::path::Path;

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, Sense, Shape, Stroke, Ui,
    UiBuilder, pos2, vec2,
};

use crate::sftp::{Entry, EntryKind, Notice, SftpBrowser, breadcrumbs};
use crate::theme::Theme;
use crate::utils::{human_size, truncate};

const TOOLBAR_HEIGHT: f32 = 32.0;
const FOOTER_HEIGHT: f32 = 28.0;
const TILE_WIDTH: f32 = 100.0;
const TILE_HEIGHT: f32 = 96.0;
const ICON_HEIGHT: f32 = 40.0;
const NAME_ROWS: usize = 2;
const NAME_FONT_SIZE: f32 = 12.5;
const CRUMB_MAX_CHARS: usize = 24;
const PADDING: f32 = 8.0;

pub enum SftpAction {
    Open(String),
    Up,
    GoTo(String),
    Refresh,
    /// Ask whether to download this entry.
    Download(Entry),
}

/// A folder: a tab on top of a back panel, and a lighter front panel.
fn paint_folder(ui: &Ui, rect: Rect, color: Color32) {
    let painter = ui.painter();
    let width = rect.height() * 1.2;
    let r = Rect::from_center_size(rect.center(), vec2(width, rect.height()));
    let back = color.gamma_multiply(0.7);
    let tab = Rect::from_min_size(r.min, vec2(r.width() * 0.42, r.height() * 0.3));
    painter.rect_filled(tab, CornerRadius::same(3), back);
    let body = Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.15), r.max);
    painter.rect_filled(body, CornerRadius::same(4), back);
    let front = Rect::from_min_max(pos2(r.left(), r.top() + r.height() * 0.32), r.max);
    painter.rect_filled(front, CornerRadius::same(4), color);
}

/// A page with its top right corner folded over, and lines of text.
fn paint_file(ui: &Ui, rect: Rect, color: Color32, background: Color32) {
    let painter = ui.painter();
    let width = rect.height() * 0.78;
    let r = Rect::from_center_size(rect.center(), vec2(width, rect.height()));
    let fold = r.width() * 0.32;
    let outline = Stroke::new(1.5, color);
    let page = vec![
        r.left_top(),
        pos2(r.right() - fold, r.top()),
        pos2(r.right(), r.top() + fold),
        r.right_bottom(),
        r.left_bottom(),
    ];
    painter.add(Shape::convex_polygon(
        page,
        color.gamma_multiply(0.15).blend(background),
        outline,
    ));
    painter.add(Shape::convex_polygon(
        vec![
            pos2(r.right() - fold, r.top()),
            pos2(r.right() - fold, r.top() + fold),
            pos2(r.right(), r.top() + fold),
        ],
        color.gamma_multiply(0.5),
        outline,
    ));
    for row in 0..3 {
        let y = r.top() + fold + 6.0 + row as f32 * 5.0;
        let right = if row == 2 {
            r.center().x
        } else {
            r.right() - 5.0
        };
        painter.line_segment(
            [pos2(r.left() + 5.0, y), pos2(right, y)],
            Stroke::new(1.2, color.gamma_multiply(0.6)),
        );
    }
}

/// A small curved arrow in the corner, as file managers mark links.
fn paint_link_badge(ui: &Ui, icon: Rect, color: Color32, background: Color32) {
    let center = pos2(icon.center().x - icon.height() * 0.45, icon.bottom() - 6.0);
    let painter = ui.painter();
    painter.circle(center, 7.0, background, Stroke::new(1.2, color));
    let stroke = Stroke::new(1.5, color);
    let tip = center + vec2(3.5, -3.0);
    painter.line_segment([center + vec2(-3.0, 3.5), tip], stroke);
    painter.line_segment([tip, tip + vec2(-3.5, 0.0)], stroke);
    painter.line_segment([tip, tip + vec2(0.0, 3.5)], stroke);
}

fn paint_icon(ui: &Ui, rect: Rect, entry: &Entry, theme: &Theme) {
    let hidden = entry.is_hidden();
    let dim = |color: Color32| {
        if hidden {
            color.gamma_multiply(0.55)
        } else {
            color
        }
    };
    match entry.kind {
        EntryKind::Folder => paint_folder(ui, rect, dim(theme.ansi[4])),
        EntryKind::File => paint_file(ui, rect, dim(theme.foreground), theme.background),
        EntryKind::Link => {
            paint_folder(ui, rect, dim(theme.ansi[6]));
            paint_link_badge(ui, rect, theme.ansi[6], theme.background);
        }
    }
}

/// One entry: its icon and up to two centered lines of its name.
fn tile(ui: &mut Ui, entry: &Entry, selected: bool, theme: &Theme) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(TILE_WIDTH, TILE_HEIGHT), Sense::click());
    let background = rect.shrink(2.0);
    if selected {
        ui.painter()
            .rect_filled(background, CornerRadius::same(6), theme.selection);
    } else if response.hovered() {
        ui.painter().rect_filled(
            background,
            CornerRadius::same(6),
            theme.foreground.gamma_multiply(0.08),
        );
    }
    let icon = Rect::from_min_size(
        pos2(rect.left(), rect.top() + PADDING),
        vec2(rect.width(), ICON_HEIGHT),
    );
    paint_icon(ui, icon, entry, theme);

    let color = if entry.is_hidden() {
        theme.foreground.gamma_multiply(0.6)
    } else {
        theme.foreground
    };
    let mut job = LayoutJob::simple(
        entry.name.clone(),
        FontId::proportional(NAME_FONT_SIZE),
        color,
        rect.width() - PADDING,
    );
    job.wrap.max_rows = NAME_ROWS;
    job.wrap.break_anywhere = true;
    job.halign = Align::Center;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .galley(pos2(rect.center().x, icon.bottom() + 6.0), galley, color);

    let details = match entry.kind {
        EntryKind::File => format!("{}\n{}", entry.name, human_size(entry.size)),
        _ => format!("{}\n{}", entry.name, entry.kind_name()),
    };
    response.on_hover_text(details)
}

/// Up, and each folder of the path as a button that goes there.
fn toolbar(ui: &mut Ui, browser: &SftpBrowser, action: &mut Option<SftpAction>) {
    let path = browser.path.clone().unwrap_or_default();
    ui.horizontal_centered(|ui| {
        let can_go_up = !path.is_empty() && path != "/";
        if ui
            .add_enabled(can_go_up, egui::Button::new("⬆ Up"))
            .on_hover_text("Parent folder")
            .clicked()
        {
            *action = Some(SftpAction::Up);
        }
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if browser.is_loading() {
                ui.spinner();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("sftp-path")
                    .stick_to_right(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let crumbs = breadcrumbs(&path);
                            let last = crumbs.len() - 1;
                            for (index, (name, full)) in crumbs.into_iter().enumerate() {
                                if index > 1 {
                                    ui.weak("/");
                                }
                                let text = egui::RichText::new(truncate(&name, CRUMB_MAX_CHARS));
                                let text = if index == last { text.strong() } else { text };
                                let button = egui::Button::new(text).frame(index == last);
                                if ui.add(button).on_hover_text(&full).clicked() {
                                    *action = Some(SftpAction::GoTo(full));
                                }
                            }
                        });
                    });
            });
        });
    });
}

fn footer(ui: &mut Ui, browser: &mut SftpBrowser, theme: &Theme, download_folder: &Path) {
    ui.horizontal_centered(|ui| {
        let running: Vec<String> = browser.downloading().map(str::to_string).collect();
        if !running.is_empty() {
            ui.spinner();
            ui.label(format!(
                "Downloading {}…",
                truncate(&running.join(", "), 60)
            ));
            return;
        }
        let notice = match &browser.notice {
            Some(Notice::Done(message)) => Some((message.clone(), theme.ansi[2])),
            Some(Notice::Failed(message)) => Some((message.clone(), theme.ansi[1])),
            None => None,
        };
        match notice {
            Some((message, color)) => {
                ui.colored_label(color, truncate(&message, 120))
                    .on_hover_text(&message);
                if ui.small_button("×").clicked() {
                    browser.notice = None;
                }
            }
            None => {
                ui.weak(format!(
                    "Right-click to download. Downloads go to {}",
                    download_folder.display()
                ));
            }
        }
    });
}

fn centered_text(ui: &Ui, rect: Rect, text: &str) {
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(14.0),
        ui.visuals().weak_text_color(),
    );
}

/// Draws the browser in `rect`, below the pane's header, and returns what
/// the user asked for.
pub fn show(
    ui: &mut Ui,
    rect: Rect,
    browser: &mut SftpBrowser,
    theme: &Theme,
    download_folder: &Path,
) -> Option<SftpAction> {
    let mut action = None;
    let line = Stroke::new(1.0, theme.foreground.gamma_multiply(0.15));

    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), TOOLBAR_HEIGHT));
    let foot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - FOOTER_HEIGHT), rect.max);
    let mut files = Rect::from_min_max(
        pos2(rect.left(), bar.bottom()),
        pos2(rect.right(), foot.top()),
    );
    ui.painter().hline(rect.x_range(), bar.bottom(), line);
    ui.painter().hline(rect.x_range(), foot.top(), line);

    ui.scope_builder(
        UiBuilder::new().max_rect(bar.shrink2(vec2(PADDING, 0.0))),
        |ui| {
            toolbar(ui, browser, &mut action);
        },
    );
    ui.scope_builder(
        UiBuilder::new().max_rect(foot.shrink2(vec2(PADDING, 0.0))),
        |ui| {
            footer(ui, browser, theme, download_folder);
        },
    );

    if browser.path.is_none() {
        match &browser.error {
            Some(error) => {
                let message = format!("Could not open SFTP: {error}");
                ui.scope_builder(
                    UiBuilder::new().max_rect(files.shrink(PADDING * 2.0)),
                    |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(files.height() / 2.0 - 50.0);
                            ui.label(egui::RichText::new(message).strong());
                            ui.add_space(6.0);
                            if ui.button("Try again").clicked() {
                                action = Some(SftpAction::Refresh);
                            }
                        });
                    },
                );
            }
            None => centered_text(ui, files, "Opening SFTP…"),
        }
        return action;
    }

    if let Some(error) = browser.error.clone() {
        let banner = Rect::from_min_size(files.min, vec2(files.width(), TOOLBAR_HEIGHT));
        files.min.y = banner.bottom();
        ui.painter()
            .rect_filled(banner, 0.0, theme.ansi[1].gamma_multiply(0.18));
        ui.scope_builder(
            UiBuilder::new().max_rect(banner.shrink2(vec2(PADDING, 0.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    ui.colored_label(theme.ansi[1], truncate(&error, 140))
                        .on_hover_text(&error);
                    if ui.small_button("×").clicked() {
                        browser.error = None;
                    }
                });
            },
        );
    }

    let show_hidden = browser.show_hidden;
    let visible: Vec<Entry> = browser
        .entries
        .iter()
        .filter(|entry| show_hidden || !entry.is_hidden())
        .cloned()
        .collect();
    if visible.is_empty() {
        let message = if browser.entries.is_empty() {
            "This folder is empty."
        } else {
            "Only hidden files here. Turn on Show hidden to see them."
        };
        centered_text(ui, files, message);
        return action;
    }

    let mut selected = browser.selected.clone();
    ui.scope_builder(UiBuilder::new().max_rect(files.shrink(4.0)), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("sftp-files", browser.path.clone()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for entry in &visible {
                        let is_selected = selected.as_deref() == Some(entry.name.as_str());
                        let response = tile(ui, entry, is_selected, theme);
                        if response.clicked() || response.secondary_clicked() {
                            selected = Some(entry.name.clone());
                        }
                        if response.double_clicked() && entry.can_open() {
                            action = Some(SftpAction::Open(entry.name.clone()));
                        }
                        response.context_menu(|ui| {
                            if entry.can_open() && ui.button("Open").clicked() {
                                action = Some(SftpAction::Open(entry.name.clone()));
                                ui.close();
                            }
                            if ui.button("Download").clicked() {
                                action = Some(SftpAction::Download(entry.clone()));
                                ui.close();
                            }
                        });
                    }
                });
            });
    });
    browser.selected = selected;
    action
}

/// The question the download dialog asks about `entry`.
pub fn confirm_message(entry: &Entry) -> String {
    format!(
        "Do you want to download the {} \"{}\"?",
        entry.kind_name(),
        entry.name
    )
}
