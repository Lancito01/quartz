//! Each drive with its free space and how full it is.

use quartz_widget::{
    Rect,
    flyout::{Ink, Look, Part, Role, Sheet, Sign},
    lay::{Column, NEAR, PAD, SMALL, aligned, part, text},
    private::system::{Disk, amount},
};

fn disks(column: &mut Column, high: f32, disks: &[Disk]) {
    const EACH: f32 = 2.6;
    column.heading("Disks");
    if disks.is_empty() {
        return column.nothing(Sign::Offline, "No disks");
    }
    let rem = column.rem;
    let tile = column.tile((EACH * disks.len() as f32 + 0.6) * rem, NEAR);
    column.put(part("disks tile", tile, Look::Tile { lit: false }));
    let (x, wide) = (tile.x + PAD * rem, tile.width - 2.0 * PAD * rem);
    let left = (0.4 * wide).round();
    for (at, disk) in disks.iter().enumerate() {
        let id = &disk.letter;
        let y = tile.y + (0.45 + EACH * at as f32) * rem;
        let name = format!("{} {}", disk.letter, disk.name)
            .trim_end()
            .to_owned();
        let said = match disk.space {
            Some((free, all)) => format!("{} free of {}", amount(free), amount(all)),
            None => "Not answering".into(),
        };
        let rect = Rect::new(x, y, left - 0.5 * rem, 1.6 * rem);
        let look = text(&name, SMALL * rem, Ink::Text);
        column.put(part(&format!("disk {id} name"), rect, look));
        let rect = Rect::new(x + left, y, wide - left, 1.6 * rem);
        let look = aligned(text(&said, SMALL * rem, Ink::Quiet), false, 1.0);
        column.put(Part {
            name: format!("{name}: {said}"),
            role: Role::Text,
            ..part(&format!("disk {id} space"), rect, look)
        });
        if let Some((free, all)) = disk.space.filter(|(_, all)| *all > 0) {
            let share = (1.0 - free as f64 / all as f64).clamp(0.0, 1.0) as f32;
            let ink = if share * 100.0 >= high { Ink::Alert } else { Ink::Accent };
            let rect = Rect::new(x, y + 1.75 * rem, wide, 0.45 * rem);
            column.put(part(
                &format!("disk {id} meter"),
                rect,
                Look::Meter { share, ink },
            ));
        }
    }
}

pub fn sheet(drives: &[Disk], rem: f32, high: f32) -> Sheet {
    let mut column = Column::new(rem);
    disks(&mut column, high, drives);
    column.end()
}
