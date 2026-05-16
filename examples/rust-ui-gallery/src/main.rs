//! Visual showcase / regression test for the `cardputer-ui` design system.
//!
//! Every component on screen, organized into pages. Press `1`/`2`/`3` to
//! switch pages, `m` to flash a modal overlay on top of the current page,
//! `Esc` to quit. Flashing this and pressing through every page is the
//! quickest visual check that nothing in the design system regressed.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens, Rect, Size, Variant};

#[cfg(feature = "device")]
use esp_backtrace as _;

#[cfg(feature = "device")]
#[esp_hal::main]
fn main() -> ! {
    cardputer::run_device(firmware)
}

#[cfg(not(feature = "device"))]
fn main() -> std::process::ExitCode {
    cardputer::run(firmware)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Page {
    Type,
    Components,
    Containers,
}

impl Page {
    const fn label(self) -> &'static str {
        match self {
            Page::Type => "1/type",
            Page::Components => "2/components",
            Page::Containers => "3/containers",
        }
    }
    const fn title(self) -> &'static str {
        match self {
            Page::Type => "type scale",
            Page::Components => "components",
            Page::Containers => "containers",
        }
    }
}

fn firmware(p: Platform) {
    let mut page = Page::Type;
    let mut show_modal = false;

    draw_page(&p, page, show_modal);

    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }
        let mut dirty = false;
        for &c in &ev.chars {
            match c {
                '1' => {
                    page = Page::Type;
                    dirty = true;
                }
                '2' => {
                    page = Page::Components;
                    dirty = true;
                }
                '3' => {
                    page = Page::Containers;
                    dirty = true;
                }
                'm' | 'M' => {
                    show_modal = !show_modal;
                    dirty = true;
                }
                _ => {}
            }
        }
        if dirty {
            draw_page(&p, page, show_modal);
        }
        p.time.delay_ms(33);
    }
}

fn draw_page(p: &Platform, page: Page, show_modal: bool) {
    ui::layout(&p, page.title(), Some("1/2/3=page  m=modal  esc=quit"));
    ui::header_pill(p, page.label(), Variant::Primary);

    match page {
        Page::Type => draw_type(p),
        Page::Components => draw_components(p),
        Page::Containers => draw_containers(p),
    }

    if show_modal {
        ui::modal(p, "modal", "press m again to dismiss");
    }
}

// ─── Page 1: type scale + variants ───────────────────────────────────────────

fn draw_type(p: &Platform) {
    // Large size row.
    p.display.draw_text(8, 20, "size::Lg", tokens::color::MUTED);
    ui::text(p, 8, 30, "The quick brown", Size::Lg, Variant::Default);

    // Small size: one line per variant.
    p.display.draw_text(8, 56, "size::Sm in every Variant", tokens::color::MUTED);

    let variants = [
        ("Default", Variant::Default),
        ("Brand", Variant::Brand),
        ("Primary", Variant::Primary),
        ("Success", Variant::Success),
        ("Warning", Variant::Warning),
        ("Destructive", Variant::Destructive),
        ("Muted", Variant::Muted),
    ];
    for (i, (name, v)) in variants.iter().enumerate() {
        let y = 68 + (i as i32) * 8;
        ui::text(p, 12, y, name, Size::Sm, *v);
    }
}

// ─── Page 2: badges, key_value, progress, modifiers ──────────────────────────

fn draw_components(p: &Platform) {
    // Row of badges, one per semantic variant.
    p.display.draw_text(8, 20, "badge", tokens::color::MUTED);
    let badges = [
        ("OK", Variant::Success),
        ("WARN", Variant::Warning),
        ("FAIL", Variant::Destructive),
        ("INFO", Variant::Primary),
    ];
    let mut x = 8;
    for (label, v) in badges {
        ui::badge(p, x, 30, label, v);
        x += (label.len() as i32) * 6 + 12;
    }

    // Key/value rows.
    p.display.draw_text(8, 50, "key_value", tokens::color::MUTED);
    ui::key_value(p, 60, "ssid", "home-network");
    ui::key_value(p, 72, "ip", "192.168.1.42");
    ui::key_value(p, 84, "rssi", "-58 dBm");

    // Progress bars at three fills.
    p.display.draw_text(8, 98, "progress", tokens::color::MUTED);
    ui::progress(p, Rect::new(8, 110, 70, 8), 0.3, Variant::Success);
    ui::progress(p, Rect::new(85, 110, 70, 8), 0.6, Variant::Warning);
    ui::progress(p, Rect::new(162, 110, 70, 8), 0.95, Variant::Destructive);
}

// ─── Page 3: card, list_item, key_cap ────────────────────────────────────────

fn draw_containers(p: &Platform) {
    // A card with title on the left.
    let card_rect = Rect::new(8, 20, 110, 60);
    let inner = ui::card(p, card_rect, Some("card"));
    ui::text(p, inner.x, inner.y, "title + body,", Size::Sm, Variant::Default);
    ui::text(p, inner.x, inner.y + 10, "in a panel.", Size::Sm, Variant::Default);
    ui::text(p, inner.x, inner.y + 22, "(border)", Size::Sm, Variant::Muted);

    // A short list on the right.
    p.display.draw_text(128, 22, "list_item", tokens::color::MUTED);
    ui::list_item(p, Rect::new(126, 32, 106, 12), "alpha", Some("a"), false);
    ui::list_item(p, Rect::new(126, 44, 106, 12), "bravo", Some("b"), true);
    ui::list_item(p, Rect::new(126, 56, 106, 12), "charlie", Some("c"), false);
    ui::list_item(p, Rect::new(126, 68, 106, 12), "delta", Some("d"), false);

    // Key-cap row beneath both.
    p.display.draw_text(8, 88, "key_cap (pressed=blue)", tokens::color::MUTED);
    let caps = [("Q", false), ("W", false), ("E", true), ("R", false), ("T", false)];
    let mut x = 8;
    for (label, pressed) in caps {
        ui::key_cap(p, x, 100, label, pressed);
        x += 20;
    }
}
