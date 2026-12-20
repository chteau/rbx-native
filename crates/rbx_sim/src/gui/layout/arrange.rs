//! `UIListLayout` and `UIGridLayout`: where they put their siblings, and
//! the `AbsoluteContentSize` that leaves them.

use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{constrained, flag, float, item, udim, udim2};

/// The siblings in the order a layout object sorts them: `LayoutOrder`
/// (then child order) or `Name`; visible ones only.
fn sorted(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    layout: Ref,
    rects: &[(Ref, [f32; 4])],
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rects.len())
        .filter(|&i| flag(dom, db, rects[i].0, "Visible"))
        .collect();
    if item(dom, db, layout, "SortOrder", "SortOrder") == "Name" {
        order.sort_by(|&a, &b| {
            let name = |i: usize| dom.get(rects[i].0).map(|x| x.name().to_owned());
            name(a).cmp(&name(b))
        });
    } else {
        order.sort_by_key(|&i| float(dom, db, rects[i].0, "LayoutOrder") as i64);
    }
    order
}

fn align(along: &str, free: f32) -> f32 {
    match along {
        "Center" => free / 2.0,
        "Right" | "Bottom" => free,
        _ => 0.0,
    }
}

/// `UIListLayout`: the items one after another along its direction,
/// aligned in the content box. Gives `AbsoluteContentSize`, the run they
/// make and the widest of them across (visible items only).
pub(super) fn list_layout(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    list: Ref,
    content: [f32; 4],
    rects: &mut [(Ref, [f32; 4])],
) -> [f32; 2] {
    let vertical = item(dom, db, list, "FillDirection", "FillDirection") != "Horizontal";
    let (main, cross) = if vertical { (1, 0) } else { (0, 1) };
    let pad = udim(dom, db, list, "Padding");
    let gap = content[2 + main] * pad[0] + pad[1];
    let order = sorted(dom, db, list, rects);
    let total: f32 = order.iter().map(|&i| rects[i].1[2 + main]).sum::<f32>()
        + gap * order.len().saturating_sub(1) as f32;
    let h = item(dom, db, list, "HorizontalAlignment", "HorizontalAlignment");
    let v = item(dom, db, list, "VerticalAlignment", "VerticalAlignment");
    let (main_align, cross_align) = if vertical { (v, h) } else { (h, v) };
    let mut at = content[main] + align(main_align, content[2 + main] - total);
    let mut extent = [0.0; 2];
    extent[main] = total;
    for i in order {
        let rect = &mut rects[i].1;
        rect[main] = at;
        rect[cross] = content[cross] + align(cross_align, content[2 + cross] - rect[2 + cross]);
        at += rect[2 + main] + gap;
        extent[cross] = f32::max(extent[cross], rect[2 + cross]);
    }
    extent
}

/// A grid's cell size, gap, cells per line and the extent `count` cells
/// cover, in a content box of `inner` pixels.
pub(super) fn grid_cells(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    grid: Ref,
    inner: [f32; 2],
    count: usize,
) -> ([f32; 2], [f32; 2], usize, [f32; 2]) {
    let cell = udim2(dom, db, grid, "CellSize");
    let pad = udim2(dom, db, grid, "CellPadding");
    let size = [inner[0] * cell[0] + cell[1], inner[1] * cell[2] + cell[3]];
    let gap = [inner[0] * pad[0] + pad[1], inner[1] * pad[2] + pad[3]];
    let main = usize::from(item(dom, db, grid, "FillDirection", "FillDirection") == "Vertical");
    let per_line = match float(dom, db, grid, "FillDirectionMaxCells") as usize {
        0 => ((inner[main] + gap[main]) / (size[main] + gap[main]).max(1e-6))
            .floor()
            .max(1.0) as usize,
        limit => limit,
    };
    let run = |n: usize, axis: usize| match n {
        0 => 0.0,
        n => n as f32 * size[axis] + (n - 1) as f32 * gap[axis],
    };
    let mut extent = [0.0; 2];
    extent[main] = run(count.min(per_line), main);
    extent[1 - main] = run(count.div_ceil(per_line), 1 - main);
    (size, gap, per_line, extent)
}

/// `UIGridLayout`: cells filled a line at a time from the aligned corner,
/// each item taking the cell's size through its own constraints, centred in
/// its cell. Gives `AbsoluteContentSize`, the extent the cells cover.
pub(super) fn grid_layout(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    grid: Ref,
    content: [f32; 4],
    rects: &mut [(Ref, [f32; 4])],
) -> [f32; 2] {
    let order = sorted(dom, db, grid, rects);
    let inner = [content[2], content[3]];
    let (size, gap, per_line, extent) = grid_cells(dom, db, grid, inner, order.len());
    let main = usize::from(item(dom, db, grid, "FillDirection", "FillDirection") == "Vertical");
    let h = item(dom, db, grid, "HorizontalAlignment", "HorizontalAlignment");
    let v = item(dom, db, grid, "VerticalAlignment", "VerticalAlignment");
    let origin = [
        content[0] + align(h, inner[0] - extent[0]),
        content[1] + align(v, inner[1] - extent[1]),
    ];
    for (n, i) in order.into_iter().enumerate() {
        let mut at = [0.0; 2];
        at[main] = (n % per_line) as f32 * (size[main] + gap[main]);
        at[1 - main] = (n / per_line) as f32 * (size[1 - main] + gap[1 - main]);
        let [w, h] = constrained(dom, db, rects[i].0, size);
        rects[i].1 = [
            origin[0] + at[0] + (size[0] - w) / 2.0,
            origin[1] + at[1] + (size[1] - h) / 2.0,
            w,
            h,
        ];
    }
    extent
}
