//! A pane's row of tabs, which can be clicked, closed and dragged into a new order.

use egui::{CursorIcon, Id, Rect, Sense, Stroke, Ui, pos2, vec2};

use crate::theme::Theme;
use crate::utils::truncate;

const TITLE_MAX_CHARS: usize = 22;

pub enum TabEvent {
    Select(usize),
    Close(usize),
    /// The tab at the first index was dragged to the second.
    Move(usize, usize),
}

/// One tab in a strip. `id` stays the same when the tab moves, so a drag
/// isn't lost when the tab changes places under the pointer.
pub struct TabLabel {
    pub id: u64,
    pub title: String,
}

/// Draws one tab: its title, a close mark inside it, and a line on its right.
fn tab(ui: &mut Ui, id: Id, title: &str, active: bool, theme: &Theme) -> (egui::Response, bool) {
    const PADDING: f32 = 10.0;
    const CLOSE_SIZE: f32 = 18.0;
    const CLOSE_ARM: f32 = 3.5;

    let line = theme.foreground.gamma_multiply(0.25);
    let dimmed = theme.foreground.gamma_multiply(0.65);
    let text_color = if active { theme.foreground } else { dimmed };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(truncate(title, TITLE_MAX_CHARS), font, text_color);
    let width = PADDING + galley.size().x + 4.0 + CLOSE_SIZE + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, ui.available_height()), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let close_center = pos2(rect.right() - 4.0 - CLOSE_SIZE / 2.0, rect.center().y);
    let close_rect = Rect::from_center_size(close_center, vec2(CLOSE_SIZE, CLOSE_SIZE));
    let close = ui
        .interact(close_rect, id.with("close"), Sense::click())
        .on_hover_text("Close tab");

    // Stay inside the pane's own border lines.
    let fill_rect = rect.shrink2(vec2(0.0, 1.0));
    if active {
        ui.painter().rect_filled(fill_rect, 0.0, theme.selection);
    } else if response.contains_pointer() {
        ui.painter()
            .rect_filled(fill_rect, 0.0, theme.foreground.gamma_multiply(0.08));
    }
    if response.dragged() {
        ui.painter()
            .rect_filled(fill_rect, 0.0, theme.cursor.gamma_multiply(0.2));
    }
    ui.painter().vline(
        rect.right() - 0.5,
        fill_rect.y_range(),
        Stroke::new(1.0, line),
    );
    let text_pos = pos2(
        rect.left() + PADDING,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(text_pos, galley, text_color);

    let mark_color = if close.contains_pointer() {
        theme.ansi[9]
    } else {
        text_color
    };
    let stroke = Stroke::new(1.4, mark_color);
    for (dx, dy) in [(CLOSE_ARM, CLOSE_ARM), (CLOSE_ARM, -CLOSE_ARM)] {
        let arm = vec2(dx, dy);
        ui.painter()
            .line_segment([close_center - arm, close_center + arm], stroke);
    }

    let closed = close.clicked();
    let response = if response.dragged() {
        response.on_hover_cursor(CursorIcon::Grabbing)
    } else {
        response.on_hover_text(title)
    };
    (response, closed)
}

/// Where a tab dragged to `pointer_x` belongs: after every other tab whose
/// middle it has passed. Comparing with the middles of the *other* tabs keeps
/// it from flipping back and forth when tabs have different widths.
fn drop_index(rects: &[Rect], dragged: usize, pointer_x: f32) -> usize {
    rects
        .iter()
        .enumerate()
        .filter(|(index, rect)| *index != dragged && rect.center().x < pointer_x)
        .count()
}

/// Draws the tabs, scrolling sideways when they don't fit. `reserve` is the
/// width to leave free after them, so a + button stays visible.
pub fn tab_strip(
    ui: &mut Ui,
    salt: &str,
    tabs: &[TabLabel],
    active: usize,
    theme: &Theme,
    reserve: f32,
) -> Option<TabEvent> {
    let mut event = None;
    let revealed_id = Id::unique((salt, "revealed"));
    let active_id = tabs.get(active).map(|tab| tab.id);
    let current = (active_id, tabs.len());
    // Bring the active tab into view only when it changes, not on every frame,
    // or the strip could never be scrolled away from it.
    let reveal = ui.data_mut(|d| {
        let changed = d.get_temp::<(Option<u64>, usize)>(revealed_id) != Some(current);
        d.insert_temp(revealed_id, current);
        changed
    });
    let max_width = (ui.available_width() - reserve).max(0.0);
    ui.scope(|ui| {
        ui.style_mut().always_scroll_the_only_direction = true;
        ui.spacing_mut().item_spacing.x = 0.0;
        egui::ScrollArea::horizontal()
            .id_salt(salt)
            .max_width(max_width)
            .auto_shrink([true, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut rects = Vec::with_capacity(tabs.len());
                    let mut dragged = None;
                    for (index, label) in tabs.iter().enumerate() {
                        let is_active = index == active;
                        let id = Id::unique((salt, label.id));
                        let (response, closed) = tab(ui, id, &label.title, is_active, theme);
                        if is_active && reveal {
                            ui.scroll_to_rect(response.rect, None);
                        }
                        if response.dragged() {
                            dragged = Some(index);
                        }
                        if closed {
                            event = Some(TabEvent::Close(index));
                        } else if response.clicked() || response.drag_started() {
                            event = Some(TabEvent::Select(index));
                        }
                        rects.push(response.rect);
                    }
                    let pointer = ui.ctx().pointer_interact_pos();
                    if let (Some(from), Some(pointer)) = (dragged, pointer) {
                        let to = drop_index(&rects, from, pointer.x);
                        if to != from {
                            event = Some(TabEvent::Move(from, to));
                        }
                    }
                });
            });
    });
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(widths: &[f32]) -> Vec<Rect> {
        let mut x = 0.0;
        widths
            .iter()
            .map(|w| {
                let rect = Rect::from_min_size(pos2(x, 0.0), vec2(*w, 20.0));
                x += w;
                rect
            })
            .collect()
    }

    #[test]
    fn dragging_past_a_neighbours_middle_moves_the_tab() {
        let tabs = rects(&[100.0, 100.0, 100.0]);
        assert_eq!(drop_index(&tabs, 0, 120.0), 0);
        assert_eq!(drop_index(&tabs, 0, 160.0), 1);
        assert_eq!(drop_index(&tabs, 0, 290.0), 2);
        assert_eq!(drop_index(&tabs, 2, 40.0), 0);
    }

    #[test]
    fn swapped_tabs_of_different_widths_stay_put() {
        // A narrow tab dragged just past a wide tab's middle swaps with it.
        let before = rects(&[200.0, 50.0]);
        assert_eq!(drop_index(&before, 1, 90.0), 0);
        // After the swap the pointer hasn't moved, so it stays first.
        let after = rects(&[50.0, 200.0]);
        assert_eq!(drop_index(&after, 0, 90.0), 0);
    }
}
