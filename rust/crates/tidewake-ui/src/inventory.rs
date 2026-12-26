//! Backpack, Tinker Bench, kiln, chest and the Path.
//! Slot rectangles are the ones that are drawn, in the same arrangement as `inventory_ui.py`.

use crate::screens::{draw_item, from_bottom, pill, Screen, UiAction, UiInput, UiModel, UiPathNode, UiSlot};
use crate::{Button, Writer};

const SLOT_BG: [f32; 4] = [0.93, 0.91, 0.96, 1.0];
const SLOT_HOVER: [f32; 4] = [1.0, 0.97, 0.92, 1.0];
const INK: [f32; 4] = [0.24, 0.22, 0.34, 1.0];
const MUTED: [f32; 4] = [0.50, 0.47, 0.60, 1.0];
const ACCENT: [f32; 4] = [0.98, 0.64, 0.54, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

#[derive(Clone, Copy)]
struct Cell {
    kind: u8,
    index: u16,
    rect: Button,
}

struct Pack {
    panel: Button,
    cells: Vec<Cell>,
    book: Button,
    output_name: (f32, f32),
}

struct Station {
    panel: Button,
    cells: Vec<Cell>,
}

pub(crate) fn interact(model: &UiModel, input: &UiInput) -> Vec<UiAction> {
    let mut out = Vec::new();
    match model.screen {
        Screen::Backpack => {
            let pack = pack_layout(input.fw, input.fh, model.craft_n.max(2) as usize);
            if input.scroll.abs() > 0.05 && pack.book.hit(input.cursor[0], input.cursor[1]) {
                out.push(UiAction::BookScroll(if input.scroll > 0.0 { -2 } else { 2 }));
            }
            if input.left_pressed || input.right_pressed {
                if let Some(action) = press_pack(model, input, &pack) {
                    out.push(action);
                } else if !pack.panel.hit(input.cursor[0], input.cursor[1]) && model.held.is_some() {
                    out.push(UiAction::DropCursor);
                }
            }
            if input.left_released {
                if let Some(cell) = cell_at(&pack.cells, input.cursor[0], input.cursor[1]) {
                    out.push(UiAction::SlotRelease { kind: cell.kind, index: cell.index });
                }
            }
        }
        Screen::Kiln | Screen::Chest => {
            let station = if model.screen == Screen::Kiln {
                kiln_layout(input.fw, input.fh)
            } else {
                chest_layout(input.fw, input.fh)
            };
            if input.left_pressed || input.right_pressed {
                if let Some(cell) = cell_at(&station.cells, input.cursor[0], input.cursor[1]) {
                    out.push(UiAction::SlotPress {
                        kind: cell.kind,
                        index: cell.index,
                        right: input.right_pressed && !input.left_pressed,
                        shift: input.shift,
                    });
                } else if !station.panel.hit(input.cursor[0], input.cursor[1]) && model.held.is_some() {
                    out.push(UiAction::DropCursor);
                }
            }
            if input.left_released {
                if let Some(cell) = cell_at(&station.cells, input.cursor[0], input.cursor[1]) {
                    out.push(UiAction::SlotRelease { kind: cell.kind, index: cell.index });
                }
            }
        }
        Screen::Path => {
            let (panel, nodes, detail) = path_layout(input.fw, input.fh, model.path_scroll, &model.path);
            let _ = detail;
            if input.scroll.abs() > 0.05 {
                let step = if input.scroll > 0.0 { 28.0 } else { -28.0 };
                out.push(UiAction::PathScroll(step));
            }
            if input.left_pressed {
                if path_close(panel).hit(input.cursor[0], input.cursor[1]) {
                    out.push(UiAction::CloseContainer);
                } else {
                    for (i, b) in nodes {
                        if b.hit(input.cursor[0], input.cursor[1]) {
                            out.push(UiAction::PathPick(i));
                            break;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

fn press_pack(model: &UiModel, input: &UiInput, pack: &Pack) -> Option<UiAction> {
    let right = input.right_pressed && !input.left_pressed;
    if let Some(cell) = cell_at(&pack.cells, input.cursor[0], input.cursor[1]) {
        return Some(UiAction::SlotPress { kind: cell.kind, index: cell.index, right, shift: input.shift });
    }
    if !right {
        let rows = book_rows(pack.book, model.recipes.len(), model.recipe_scroll);
        for (i, rect) in rows {
            if rect.hit(input.cursor[0], input.cursor[1]) {
                let index = model.recipes.get(i).map(|r| r.index).unwrap_or(0);
                return Some(UiAction::RecipeClick(index));
            }
        }
    }
    None
}

pub(crate) fn draw_pack(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    let n = model.craft_n.max(2) as usize;
    let pack = pack_layout(input.fw, input.fh, n);
    veil(ui, input.fw, input.fh);
    panel(ui, pack.panel);
    let title = if n == 3 { "Tinker Bench" } else { "Backpack" };
    ui.text(0, title, pack.panel.x + 26.0, pack.panel.y + 36.0, 22.0, INK, false);
    ui.text(
        1,
        "Craft on the grid. Shift-click moves stacks; right-click splits.",
        pack.panel.x + 26.0,
        pack.panel.y + 58.0,
        12.0,
        MUTED,
        false,
    );
    for cell in &pack.cells {
        let slot = slot_of(model, cell.kind, cell.index);
        let ghost = cell.kind == 3;
        draw_cell(ui, input, cell.rect, slot, ghost);
    }
    if model.output.id == 0 {
        if n == 2 && model.grid.iter().all(|s| s.count == 0 || s.id == 0) {
            ui.text(1, "Need a 3x3 grid? Place a", pack.output_name.0, pack.output_name.1 - 8.0, 11.0, MUTED, false);
            ui.text(1, "Tinker Bench and right-click it.", pack.output_name.0, pack.output_name.1 + 8.0, 11.0, MUTED, false);
        }
    } else {
        ui.text(2, &model.output.label, pack.output_name.0, pack.output_name.1, 13.0, INK, false);
    }
    draw_book(ui, model, input, pack.book);
    draw_held(ui, model, input);
}

pub(crate) fn draw_kiln(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    let station = kiln_layout(input.fw, input.fh);
    veil(ui, input.fw, input.fh);
    panel(ui, station.panel);
    ui.text(0, "Kiln", station.panel.x + 26.0, station.panel.y + 34.0, 22.0, INK, false);
    ui.text(
        1,
        "Top: what to smelt. Bottom: fuel (Emberite, wood, sticks, gloom dust).",
        station.panel.x + 26.0,
        station.panel.y + 56.0,
        12.0,
        MUTED,
        false,
    );
    for cell in &station.cells {
        let slot = slot_of(model, cell.kind, cell.index);
        draw_cell(ui, input, cell.rect, slot, cell.kind == 5 && cell.index == 2);
        if cell.kind == 5 && cell.index == 0 {
            label_left_of(ui, "Smelt", cell.rect);
        }
        if cell.kind == 5 && cell.index == 1 {
            label_left_of(ui, "Fuel", cell.rect);
        }
    }
    if let Some(flame) = station.cells.iter().find(|c| c.kind == 5 && c.index == 0) {
        let cx = flame.rect.x + flame.rect.w * 0.5;
        let cy = flame.rect.y + flame.rect.h + 22.0;
        ui.circle(cx, cy, 9.0, [0.85, 0.82, 0.88, 1.0]);
        if model.kiln_burn > 0.0 {
            ui.circle(cx, cy, 9.0 * (0.4 + 0.6 * model.kiln_burn.clamp(0.0, 1.0)), [1.0, 0.6, 0.3, 1.0]);
        }
    }
    if let Some(fuel) = station.cells.iter().find(|c| c.kind == 5 && c.index == 1) {
        let x = fuel.rect.x + fuel.rect.w + 30.0;
        let y = fuel.rect.y + fuel.rect.h * 0.5;
        ui.round_rect(x, y, 80.0, 10.0, 5.0, [0.85, 0.82, 0.88, 1.0]);
        ui.round_rect(x, y, 80.0 * model.kiln_prog.clamp(0.0, 1.0), 10.0, 5.0, ACCENT);
    }
    if let Some(out) = station.cells.iter().find(|c| c.kind == 5 && c.index == 2) {
        let hint_x = out.rect.x + out.rect.w + 12.0;
        let hint_right = station.panel.x + station.panel.w - 16.0;
        draw_wrapped(ui, &model.kiln_hint, hint_x, out.rect.y + out.rect.h * 0.55, hint_right, 12.0, MUTED);
    }
    draw_held(ui, model, input);
}

pub(crate) fn draw_chest(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    let station = chest_layout(input.fw, input.fh);
    veil(ui, input.fw, input.fh);
    panel(ui, station.panel);
    ui.text(0, "Chest", station.panel.x + 26.0, station.panel.y + 34.0, 22.0, INK, false);
    if let Some(label) = station.cells.iter().find(|c| c.kind == 1) {
        ui.text(2, "Backpack", label.rect.x, label.rect.y - 16.0, 13.0, MUTED, false);
    }
    for cell in &station.cells {
        draw_cell(ui, input, cell.rect, slot_of(model, cell.kind, cell.index), false);
    }
    draw_held(ui, model, input);
}

pub(crate) fn draw_path(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    let (panel, nodes, detail) = path_layout(input.fw, input.fh, model.path_scroll, &model.path);
    veil(ui, input.fw, input.fh);
    panel_box(ui, panel);
    let remembered = model.path.iter().filter(|n| n.done).count();
    ui.text(0, "The Path", panel.x + 28.0, panel.y + 36.0, 26.0, INK, false);
    ui.text(
        1,
        &format!("{remembered} of {} remembered with this sky", model.path.len()),
        panel.x + 180.0,
        panel.y + 38.0,
        13.0,
        MUTED,
        false,
    );
    pill(ui, path_close(panel), "Close", true, input);
    let nodes_pos: Vec<(usize, Button)> = nodes;
    for (i, node) in model.path.iter().enumerate() {
        let Some(parent) = node.parent else { continue };
        let Some((_, a)) = nodes_pos.iter().find(|(k, _)| *k == parent) else { continue };
        let Some((_, b)) = nodes_pos.iter().find(|(k, _)| *k == i) else { continue };
        let col = if model.path[parent].done && node.done { ACCENT } else { [0.80, 0.76, 0.84, 1.0] };
        let x0 = a.x + a.w;
        let y0 = a.y + a.h * 0.5;
        let x1 = b.x;
        let y1 = b.y + b.h * 0.5;
        let mx = (x0 + x1) * 0.5;
        ui.rect(x0, y0 - 1.2, (mx - x0).max(2.0), 2.4, col);
        let top = y0.min(y1);
        let bot = y0.max(y1);
        ui.rect(mx - 1.2, top, 2.4, (bot - top).max(2.4), col);
        ui.rect(mx, y1 - 1.2, (x1 - mx).max(2.0), 2.4, col);
    }
    for (i, rect) in &nodes_pos {
        let node = &model.path[*i];
        let locked = node.parent.is_some_and(|p| !model.path[p].done);
        let sel = *i == model.path_sel;
        let (bg, ink) = if node.done {
            (ACCENT, WHITE)
        } else if locked {
            ([0.90, 0.88, 0.93, 1.0], [0.50, 0.46, 0.58, 1.0])
        } else {
            ([0.99, 0.97, 0.95, 1.0], INK)
        };
        ui.round_rect(rect.x, rect.y, rect.w, rect.h, 10.0, bg);
        if sel || rect.hit(input.cursor[0], input.cursor[1]) {
            ui.border(rect.x, rect.y, rect.w, rect.h, 2.0, ACCENT);
        }
        ui.text(2, &node.title, rect.x + rect.w * 0.5, rect.y + rect.h * 0.68, 13.0, ink, true);
    }
    ui.round_rect(detail.x, detail.y, detail.w, detail.h, 12.0, [0.97, 0.95, 0.98, 1.0]);
    let Some(node) = model.path.get(model.path_sel).or(model.path.first()) else { return };
    let status = if node.done {
        "Remembered with this sky"
    } else if node.parent.is_some_and(|p| !model.path[p].done) {
        "Locked until you finish the step before"
    } else {
        "Not yet — here is how"
    };
    ui.text(0, &node.title, detail.x + 16.0, detail.y + 28.0, 20.0, INK, false);
    let sw = ui.fonts.width(1, status, 12.0);
    ui.text(1, status, detail.x + detail.w - 16.0 - sw, detail.y + 28.0, 12.0, if node.done { ACCENT } else { MUTED }, false);
    ui.text(1, &node.how, detail.x + 16.0, detail.y + 58.0, 14.0, INK, false);
}

fn draw_book(ui: &mut Writer, model: &UiModel, input: &UiInput, book: Button) {
    ui.round_rect(book.x, book.y, book.w, book.h, 12.0, [0.97, 0.95, 0.98, 1.0]);
    ui.text(2, "Recipe book", book.x + 14.0, book.y + 22.0, 14.0, INK, false);
    let fill = "click to fill";
    let fill_w = ui.fonts.width(1, fill, 11.0);
    ui.text(1, fill, book.x + book.w - 14.0 - fill_w, book.y + 22.0, 11.0, MUTED, false);
    let rows = book_rows(book, model.recipes.len(), model.recipe_scroll);
    for (i, rect) in rows {
        let Some(rec) = model.recipes.get(i) else { continue };
        let hover = rect.hit(input.cursor[0], input.cursor[1]);
        ui.round_rect(rect.x, rect.y, rect.w, rect.h, 8.0, [1.0, 1.0, 1.0, if hover { 1.0 } else { 0.55 }]);
        if hover && rec.ready {
            ui.border(rect.x, rect.y, rect.w, rect.h, 2.0, ACCENT);
        }
        let shown = UiSlot::of(rec.result, "", rec.count as i32);
        let alpha_slot = shown;
        draw_stack(ui, rect.x + 4.0, rect.y + 4.0, rect.h - 8.0, &alpha_slot, !rec.ready);
        ui.text(2, &rec.title, rect.x + rect.h, rect.y + 16.0, 12.0, if rec.ready { INK } else { MUTED }, false);
        ui.text(1, &rec.needs, rect.x + rect.h, rect.y + rect.h - 8.0, 10.0, MUTED, false);
    }
    let vis = ((book.h - 50.0) / 40.0).floor().max(1.0) as i32;
    if model.recipes.len() as i32 > vis {
        let start = model.recipe_scroll.max(0);
        let end = (start + vis).min(model.recipes.len() as i32);
        ui.text(
            1,
            &format!("scroll  ·  {}-{} of {}", start + 1, end, model.recipes.len()),
            book.x + book.w * 0.5,
            book.y + book.h - 12.0,
            11.0,
            MUTED,
            true,
        );
    }
}

fn draw_cell(ui: &mut Writer, input: &UiInput, rect: Button, slot: &UiSlot, ghost: bool) {
    let hover = rect.hit(input.cursor[0], input.cursor[1]);
    if ghost {
        ui.round_rect(rect.x - 4.0, rect.y - 4.0, rect.w + 8.0, rect.h + 8.0, 10.0, [1.0, 0.9, 0.82, 1.0]);
    }
    ui.round_rect(rect.x, rect.y, rect.w, rect.h, 8.0, if hover { SLOT_HOVER } else { SLOT_BG });
    if hover {
        ui.border(rect.x, rect.y, rect.w, rect.h, 2.0, ACCENT);
    }
    draw_stack(ui, rect.x, rect.y, rect.w, slot, false);
    if hover && slot.id != 0 && slot.count > 0 && !slot.label.is_empty() {
        let extra = if slot.max_uses > 0 { format!("  ({}/{} uses left)", slot.uses.max(0), slot.max_uses) } else { String::new() };
        let tip = format!("{}{extra}", slot.label);
        let tw = ui.fonts.width(2, &tip, 12.0) + 16.0;
        let tx = input.cursor[0] + 14.0;
        let ty = (input.cursor[1] - 28.0).max(8.0);
        ui.round_rect(tx, ty, tw, 24.0, 6.0, [0.24, 0.20, 0.34, 0.95]);
        ui.text(2, &tip, tx + 8.0, ty + 17.0, 12.0, WHITE, false);
    }
}

fn draw_stack(ui: &mut Writer, x: f32, y: f32, size: f32, slot: &UiSlot, dim: bool) {
    if slot.id == 0 || slot.count <= 0 {
        return;
    }
    draw_item(ui, x + size * 0.08, y + size * 0.08, size * 0.84, slot.id, slot.count);
    if dim {
        ui.rect(x, y, size, size, [1.0, 1.0, 1.0, 0.45]);
    }
    if slot.max_uses > 0 && slot.uses < slot.max_uses {
        let f = (slot.uses as f32 / slot.max_uses as f32).clamp(0.0, 1.0);
        let bw = size - 12.0;
        ui.rect_front(x + 6.0, y + size - 8.0, bw, 3.5, [0.2, 0.15, 0.3, 0.5]);
        ui.rect_front(x + 6.0, y + size - 8.0, bw * f, 3.5, [0.4 + 0.6 * (1.0 - f), 0.9 * f + 0.2, 0.4, 1.0]);
    }
}

fn draw_held(ui: &mut Writer, model: &UiModel, input: &UiInput) {
    if let Some(slot) = &model.held {
        draw_stack(ui, input.cursor[0] - 18.0, input.cursor[1] - 18.0, 40.0, slot, false);
    }
}

fn slot_of(model: &UiModel, kind: u8, index: u16) -> &UiSlot {
    let i = index as usize;
    match kind {
        0 => model.hotbar.get(i),
        1 => model.bag.get(i),
        2 => model.grid.get(i),
        3 => Some(&model.output),
        4 => model.chest.get(i),
        5 => match index {
            0 => Some(&model.kiln_in),
            1 => Some(&model.kiln_fuel),
            _ => Some(&model.kiln_out),
        },
        _ => None,
    }
    .unwrap_or(&EMPTY)
}

static EMPTY: UiSlot = UiSlot { id: 0, label: String::new(), count: 0, uses: 0, max_uses: 0 };

fn cell_at(cells: &[Cell], x: f32, y: f32) -> Option<Cell> {
    cells.iter().copied().find(|c| c.rect.hit(x, y))
}

/// How many recipe rows fit in the book at this window size.
pub fn book_page_rows(fw: f32, fh: f32) -> i32 {
    let pack = pack_layout(fw.max(1.0), fh.max(1.0), 2);
    ((pack.book.h - 50.0) / 40.0).floor().max(1.0) as i32
}

fn book_rows(book: Button, len: usize, scroll: i32) -> Vec<(usize, Button)> {
    let rh = 40.0;
    let vis = ((book.h - 50.0) / rh).floor().max(1.0) as usize;
    let start = scroll.max(0) as usize;
    (0..vis)
        .filter_map(|k| {
            let i = start + k;
            if i >= len {
                return None;
            }
            let y = book.y + 36.0 + k as f32 * rh;
            Some((
                i,
                Button { x: book.x + 8.0, y, w: book.w - 16.0, h: rh - 4.0 },
            ))
        })
        .collect()
}

/// Python's panel is centred. `python_bottom` is the slot's lower edge in a y-up window.
fn slot_top(fh: f32, python_bottom: f32, size: f32) -> f32 {
    fh - python_bottom - size
}

fn pack_layout(fw: f32, fh: f32, n: usize) -> Pack {
    let size: f32 = 46.0;
    let gap: f32 = 6.0;
    let step = size + gap;
    let left_w = 9.0 * step + 40.0;
    let right_w = 330.0;
    let pw = (left_w + right_w + 30.0).min(fw - 20.0);
    let ph = (5.0 * step + 3.0 * step + 170.0).min(fh - 20.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let panel = Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph };
    let mut cells = Vec::new();
    let hot_bottom = py + 24.0;
    for k in 0..9 {
        let x = px + 26.0 + k as f32 * step;
        let y = slot_top(fh, hot_bottom, size);
        cells.push(Cell { kind: 0, index: k, rect: Button { x, y, w: size, h: size } });
    }
    for k in 0..27 {
        let col = k % 9;
        let row = k / 9;
        let python_bottom = hot_bottom + (2 - row) as f32 * step + size + gap * 3.0;
        let x = px + 26.0 + col as f32 * step;
        let y = slot_top(fh, python_bottom, size);
        cells.push(Cell { kind: 1, index: k as u16, rect: Button { x, y, w: size, h: size } });
    }
    let gx = px + 26.0 + (3 - n) as f32 * step * 0.5;
    let gy = py + ph - 80.0 - n as f32 * step;
    for k in 0..n * n {
        let c = k % n;
        let r = k / n;
        let python_bottom = gy + (n - 1 - r) as f32 * step;
        let x = gx + c as f32 * step;
        let y = slot_top(fh, python_bottom, size);
        cells.push(Cell { kind: 2, index: k as u16, rect: Button { x, y, w: size, h: size } });
    }
    let ax = px + 26.0 + 3.0 * step + 14.0;
    let ay = gy + n as f32 * step * 0.5 - size * 0.5;
    let ox = ax + 46.0;
    cells.push(Cell {
        kind: 3,
        index: 0,
        rect: Button { x: ox, y: slot_top(fh, ay, size), w: size, h: size },
    });
    let book_h = ph - 48.0;
    let book = Button {
        x: px + left_w + 10.0,
        // Python's book sits on the panel's right, from 24px above the bottom to 24px below the top.
        y: fh - (py + 24.0 + book_h),
        w: (px + pw - 16.0 - (px + left_w + 10.0)).clamp(0.0, right_w),
        h: book_h,
    };
    let name_at = (ox + size + 14.0, slot_top(fh, ay, size) + size * 0.62);
    Pack { panel, cells, book, output_name: name_at }
}

fn carrier(px: f32, py: f32, fh: f32, size: f32, gap: f32) -> Vec<Cell> {
    let step = size + gap;
    let hot_bottom = py + 24.0;
    let mut cells = Vec::new();
    for k in 0..9 {
        cells.push(Cell {
            kind: 0,
            index: k,
            rect: Button { x: px + 26.0 + k as f32 * step, y: slot_top(fh, hot_bottom, size), w: size, h: size },
        });
    }
    for k in 0..27 {
        let col = k % 9;
        let row = k / 9;
        let python_bottom = hot_bottom + (2 - row) as f32 * step + size + gap * 3.0;
        cells.push(Cell {
            kind: 1,
            index: k as u16,
            rect: Button {
                x: px + 26.0 + col as f32 * step,
                y: slot_top(fh, python_bottom, size),
                w: size,
                h: size,
            },
        });
    }
    cells
}

fn chest_layout(fw: f32, fh: f32) -> Station {
    let size: f32 = 46.0;
    let gap: f32 = 6.0;
    let step = size + gap;
    let pw = 9.0 * step + 46.0;
    let ph = (7.0 * step + 150.0).min(fh - 20.0);
    let px = (fw - pw.min(fw - 20.0)) * 0.5;
    let py = (fh - ph) * 0.5;
    let pw = pw.min(fw - 20.0);
    let panel = Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph };
    let mut cells = carrier(px, py, fh, size, gap);
    let top = py + ph - 60.0;
    for k in 0..27 {
        let c = k % 9;
        let r = k / 9;
        let python_bottom = top - (r as f32 + 1.0) * step;
        cells.push(Cell {
            kind: 4,
            index: k as u16,
            rect: Button { x: px + 26.0 + c as f32 * step, y: slot_top(fh, python_bottom, size), w: size, h: size },
        });
    }
    Station { panel, cells }
}

fn kiln_layout(fw: f32, fh: f32) -> Station {
    let size: f32 = 46.0;
    let gap: f32 = 6.0;
    let step = size + gap;
    let pw = (9.0 * step + 46.0).min(fw - 20.0);
    let ph = (4.0 * step + 290.0).min(fh - 20.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let panel = Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph };
    let mut cells = carrier(px, py, fh, size, gap);
    let cx = px + pw * 0.5 - 90.0;
    let top = py + ph - 90.0;
    let spots = [
        (0u16, top - size),
        (1, top - size * 2.0 - 40.0),
        (2, top - size * 1.5 - 20.0 - size * 0.5),
    ];
    for (index, python_bottom) in spots {
        let x = if index == 2 { cx + size + 30.0 + 80.0 + 30.0 } else { cx };
        cells.push(Cell {
            kind: 5,
            index,
            rect: Button { x, y: slot_top(fh, python_bottom, size), w: size, h: size },
        });
    }
    Station { panel, cells }
}

/// Python `pair_ui_path`: Close sits on the top-right of The Path card.
fn path_close(panel: Button) -> Button {
    Button { x: panel.x + panel.w - 160.0, y: panel.y + 18.0, w: 128.0, h: 36.0 }
}

fn label_left_of(ui: &mut Writer, label: &str, slot: Button) {
    let tw = ui.fonts.width(2, label, 12.0);
    ui.text(2, label, slot.x - 12.0 - tw, slot.y + slot.h * 0.65, 12.0, MUTED, false);
}

fn draw_wrapped(ui: &mut Writer, text: &str, x: f32, y: f32, right: f32, px: f32, col: [f32; 4]) {
    let max_w = (right - x).max(8.0);
    if ui.fonts.width(1, text, px) <= max_w {
        ui.text(1, text, x, y, px, col, false);
        return;
    }
    let mut line = String::new();
    let mut rest = text;
    let mut row = 0.0;
    while !rest.is_empty() && row < 2.0 {
        let mut take = rest.len();
        while take > 0 && ui.fonts.width(1, &rest[..take], px) > max_w {
            if let Some(sp) = rest[..take].rfind(' ') {
                take = sp;
            } else {
                take = take.saturating_sub(1);
            }
        }
        if take == 0 {
            take = rest.chars().next().map(|c| c.len_utf8()).unwrap_or(rest.len());
        }
        line.clear();
        line.push_str(rest[..take].trim());
        ui.text(1, &line, x, y + row * (px + 2.0), px, col, false);
        rest = rest[take..].trim_start();
        row += 1.0;
    }
}

fn path_layout(fw: f32, fh: f32, scroll: f32, nodes_in: &[UiPathNode]) -> (Button, Vec<(usize, Button)>, Button) {
    let pw = 1040.0_f32.min(fw - 20.0);
    let ph = 660.0_f32.min(fh - 20.0);
    let px = (fw - pw) * 0.5;
    let py = (fh - ph) * 0.5;
    let panel = Button { x: px, y: from_bottom(fh, py, ph), w: pw, h: ph };
    let nw = 176.0;
    let nh = 40.0;
    let gap_x = 22.0;
    let gap_y = 8.0;
    let ox = panel.x + 28.0;
    let oy = panel.y + 78.0 - scroll;
    let floor = panel.y + ph - 148.0;
    let mut nodes = Vec::new();
    for (i, node) in nodes_in.iter().enumerate() {
        let x = ox + node.col as f32 * (nw + gap_x);
        let y = oy + node.row as f32 * (nh + gap_y);
        if y >= panel.y + 64.0 && y + nh < floor && x + nw < panel.x + pw - 8.0 {
            nodes.push((i, Button { x, y, w: nw, h: nh }));
        }
    }
    let detail = Button { x: panel.x + 24.0, y: panel.y + ph - 138.0, w: pw - 48.0, h: 114.0 };
    (panel, nodes, detail)
}

fn veil(ui: &mut Writer, fw: f32, fh: f32) {
    ui.rect(0.0, 0.0, fw, fh, [0.20, 0.16, 0.32, 0.35]);
}

fn panel(ui: &mut Writer, b: Button) {
    panel_box(ui, b);
}

fn panel_box(ui: &mut Writer, b: Button) {
    ui.round_rect(b.x, b.y + 6.0, b.w, b.h, 16.0, [0.15, 0.10, 0.25, 0.18]);
    ui.round_rect(b.x, b.y, b.w, b.h, 16.0, [0.99, 0.97, 0.94, 0.97]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backpack_has_a_hotbar_a_bag_and_a_craft_grid() {
        let pack = pack_layout(1280.0, 720.0, 2);
        assert_eq!(pack.cells.iter().filter(|c| c.kind == 0).count(), 9);
        assert_eq!(pack.cells.iter().filter(|c| c.kind == 1).count(), 27);
        assert_eq!(pack.cells.iter().filter(|c| c.kind == 2).count(), 4);
        assert_eq!(pack.cells.iter().filter(|c| c.kind == 3).count(), 1);
        for cell in &pack.cells {
            assert!(pack.panel.hit(cell.rect.x + 2.0, cell.rect.y + 2.0), "slot {:?} outside the panel", cell.kind);
        }
        let hot: Vec<_> = pack.cells.iter().filter(|c| c.kind == 0).collect();
        let bag: Vec<_> = pack.cells.iter().filter(|c| c.kind == 1).collect();
        assert!(bag.iter().all(|b| b.rect.y + b.rect.h <= hot[0].rect.y + 1.0), "the bag sits above the hotbar");
        assert!(hot[0].rect.hit(hot[0].rect.x + 4.0, hot[0].rect.y + 4.0));
        assert!(!hot[0].rect.hit(hot[1].rect.x + 4.0, hot[1].rect.y + 4.0));
        let bench = pack_layout(1280.0, 720.0, 3);
        assert_eq!(bench.cells.iter().filter(|c| c.kind == 2).count(), 9);
        for fw in [700.0, 800.0, 890.0, 1280.0] {
            let narrow = pack_layout(fw, 720.0, 2);
            assert!(
                narrow.book.x + narrow.book.w <= narrow.panel.x + narrow.panel.w + 0.5,
                "book overflows at {fw}: {} > {}",
                narrow.book.x + narrow.book.w,
                narrow.panel.x + narrow.panel.w
            );
        }
    }

    #[test]
    fn chest_storage_sits_above_the_backpack() {
        let chest = chest_layout(1280.0, 720.0);
        let store: Vec<_> = chest.cells.iter().filter(|c| c.kind == 4).collect();
        let bag: Vec<_> = chest.cells.iter().filter(|c| c.kind == 1).collect();
        assert_eq!(store.len(), 27);
        assert!(store.iter().all(|c| c.rect.y + c.rect.h <= bag[0].rect.y + 1.0));
        let kiln = kiln_layout(1280.0, 720.0);
        assert_eq!(kiln.cells.iter().filter(|c| c.kind == 5).count(), 3);
        let smelt = kiln.cells.iter().find(|c| c.kind == 5 && c.index == 0).unwrap();
        assert!(smelt.rect.x > kiln.panel.x + 40.0, "Smelt label has room left of the slot");
        let out = kiln.cells.iter().find(|c| c.kind == 5 && c.index == 2).unwrap();
        assert!(
            out.rect.x + out.rect.w + 12.0 < kiln.panel.x + kiln.panel.w - 16.0,
            "result hint starts inside the kiln card"
        );
    }

    #[test]
    fn recipe_book_hint_and_path_close_stay_inside_the_card() {
        let pack = pack_layout(1280.0, 720.0, 2);
        assert!(pack.book.x + pack.book.w <= pack.panel.x + pack.panel.w + 0.5);
        let (panel, _, _) = path_layout(1280.0, 720.0, 0.0, &[]);
        let close = path_close(panel);
        assert!(close.x >= panel.x);
        assert!(close.x + close.w <= panel.x + panel.w + 0.5);
        assert!(close.y >= panel.y);
        assert!(close.y + close.h <= panel.y + panel.h);
        for fw in [700.0, 890.0, 1280.0] {
            let (narrow, _, _) = path_layout(fw, 720.0, 0.0, &[]);
            let close = path_close(narrow);
            assert!(close.x + close.w <= narrow.x + narrow.w + 0.5, "Close overflows at {fw}");
        }
    }
}
