//! Cardputer design system — shadcn-inspired tokens, variants, and components
//! for the 240×135 display.
//!
//! `no_std`. Depends only on `cardputer-hal` so it works against any backend
//! (the sim, the ESP32-S3 device backend, or any future hardware target).
//!
//! ## Philosophy
//!
//! Three layers, each built on the one below:
//!
//! 1. **Tokens** ([`tokens::color`], [`tokens::space`], [`tokens::typo`]) —
//!    the design primitives. Every component reads from here so a change
//!    propagates everywhere consistently.
//! 2. **Primitives** ([`Rect`], [`Variant`], [`Size`]) — the layout
//!    rectangle, semantic color names, font sizes. Components take these
//!    instead of raw `Color`s + magic numbers.
//! 3. **Components** ([`layout`], [`header`], [`footer`], [`text`],
//!    [`card`], [`badge`], [`key_value`], [`progress`], [`modifiers`],
//!    [`key_cap`], [`list_item`], [`modal`]) — composable building blocks.
//!    Each takes a `&Platform` plus enough geometry/variant to render.
//!
//! ## Example
//!
//! ```no_run
//! use cardputer::prelude::*;
//! use cardputer::ui::{self, Variant};
//!
//! fn firmware(p: Platform) {
//!     let content = ui::layout(&p, "my app", Some("esc=quit"));
//!     ui::text(&p, content.center_x(), content.y + 8, "Hello!",
//!              ui::Size::Lg, Variant::Primary);
//!     ui::badge(&p, content.x, content.y + 40, "READY", Variant::Success);
//!     loop { p.time.delay_ms(100); }
//! }
//! ```
//!
//! ## Constraints
//!
//! 240×135 is tiny. The design language is deliberately flat (no shadows,
//! no rounded corners, no gradients): each pixel matters too much for
//! decoration. Hierarchy is established by color (brand-orange header,
//! muted-grey labels, semantic accents) and density (the bigger 10×20 font
//! signals "important", the 6×10 font signals "detail").

#![cfg_attr(not(test), no_std)]

use cardputer_hal::{Color, KeyEvents, Platform};

// ─── Tokens ──────────────────────────────────────────────────────────────────

/// Design tokens — the constants every component reads.
pub mod tokens {
    use cardputer_hal::Color;

    /// Color palette. Use [`super::Variant`] in component APIs; this module
    /// is the source of truth for what each variant resolves to.
    pub mod color {
        use super::*;

        /// Page background.
        pub const BG: Color = Color::BLACK;
        /// Card / panel surface (subtle lift off BG).
        pub const SURFACE: Color = Color::rgb(0x14, 0x14, 0x1C);
        /// Primary foreground (values, headings).
        pub const FG: Color = Color::WHITE;
        /// Muted foreground (labels, hints, secondary text).
        pub const MUTED: Color = Color::rgb(0x80, 0x80, 0x80);
        /// Hairline borders + crosshairs.
        pub const BORDER: Color = Color::rgb(0x30, 0x30, 0x40);

        /// The M5Cardputer brand orange.
        pub const BRAND: Color = Color::rgb(0xFF, 0x80, 0x10);
        /// Primary action / focus / interactive accent.
        pub const PRIMARY: Color = Color::rgb(0x40, 0xC0, 0xFF);
        /// Good / connected / level.
        pub const SUCCESS: Color = Color::rgb(0x40, 0xC0, 0x80);
        /// Partial state / caution.
        pub const WARNING: Color = Color::rgb(0xFF, 0xC0, 0x40);
        /// Error / disconnected / game-over.
        pub const DESTRUCTIVE: Color = Color::rgb(0xC0, 0x40, 0x40);
    }

    /// Spacing scale (in pixels). Use these instead of magic numbers — when
    /// the screen later gets bigger they all scale together.
    pub mod space {
        pub const XS: i32 = 2;
        pub const SM: i32 = 4;
        pub const MD: i32 = 6;
        pub const LG: i32 = 10;
        pub const XL: i32 = 16;
    }

    /// Type scale. Two fonts ship: small 6×10 and large 10×20.
    pub mod typo {
        /// Small monospace: (width, height) per character.
        pub const SM: (i32, i32) = (6, 10);
        /// Large monospace: (width, height) per character.
        pub const LG: (i32, i32) = (10, 20);
    }
}

// ─── Primitives ──────────────────────────────────────────────────────────────

/// Semantic color variant. Components take a `Variant` so they pick the
/// right foreground/background pair from [`tokens::color`].
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Variant {
    /// Plain white-on-black text, default for most content.
    Default,
    /// Brand orange — used by the title bar; rarely needed elsewhere.
    Brand,
    /// Interactive / focus — sky blue accent.
    Primary,
    /// Good / connected / level — green accent.
    Success,
    /// Caution / partial — amber accent.
    Warning,
    /// Error / disconnected / destructive — red accent.
    Destructive,
    /// Muted gray — labels, hints, secondary text.
    Muted,
}

impl Variant {
    /// Foreground color used to draw the variant's text or fill.
    pub const fn fg(self) -> Color {
        use tokens::color::*;
        match self {
            Variant::Default => FG,
            Variant::Brand => BRAND,
            Variant::Primary => PRIMARY,
            Variant::Success => SUCCESS,
            Variant::Warning => WARNING,
            Variant::Destructive => DESTRUCTIVE,
            Variant::Muted => MUTED,
        }
    }
}

/// Font size. Maps to `draw_text` (Sm) and `draw_text_big` (Lg) under
/// the hood.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Size {
    Sm,
    Lg,
}

impl Size {
    /// `(char_width, char_height)` in pixels for this size.
    pub const fn metrics(self) -> (i32, i32) {
        match self {
            Size::Sm => tokens::typo::SM,
            Size::Lg => tokens::typo::LG,
        }
    }
}

/// A rectangle in display coordinates. The layout primitive — everything
/// else is positioned relative to one.
#[derive(Copy, Clone, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    /// Full display: 240×135.
    pub const fn screen() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 240,
            h: 135,
        }
    }
    pub const fn right(self) -> i32 {
        self.x + self.w
    }
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub const fn center_x(self) -> i32 {
        self.x + self.w / 2
    }
    pub const fn center_y(self) -> i32 {
        self.y + self.h / 2
    }
    /// Shrink uniformly by `by` pixels on every side.
    pub const fn shrink(self, by: i32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2 * by,
            h: self.h - 2 * by,
        }
    }
    /// Split off a top slice of height `h`; returns `(top, remainder)`.
    pub const fn split_top(self, h: i32) -> (Self, Self) {
        (
            Self {
                x: self.x,
                y: self.y,
                w: self.w,
                h,
            },
            Self {
                x: self.x,
                y: self.y + h,
                w: self.w,
                h: self.h - h,
            },
        )
    }
    /// Split off a bottom slice of height `h`; returns `(remainder, bottom)`.
    pub const fn split_bottom(self, h: i32) -> (Self, Self) {
        (
            Self {
                x: self.x,
                y: self.y,
                w: self.w,
                h: self.h - h,
            },
            Self {
                x: self.x,
                y: self.y + self.h - h,
                w: self.w,
                h,
            },
        )
    }
}

// ─── Components ──────────────────────────────────────────────────────────────

/// Standard screen layout: brand-orange header at top, optional footer
/// hint at bottom, returns the content rect for your firmware to draw in.
///
/// ```no_run
/// # use cardputer::prelude::*;
/// # use cardputer::ui;
/// # fn firmware(p: Platform) {
/// let content = ui::layout(&p, "settings", Some("esc=back"));
/// // draw into `content`
/// # }
/// ```
pub fn layout(p: &Platform, title: &str, footer_hint: Option<&str>) -> Rect {
    p.display.fill(tokens::color::BG);
    let (header_rect, rest) = Rect::screen().split_top(16);
    header(p, header_rect, title, None);
    if let Some(hint) = footer_hint {
        let (content, footer_rect) = rest.split_bottom(12);
        footer(p, footer_rect, hint);
        content
    } else {
        rest
    }
}

/// Brand-colored title bar. Optionally renders a status badge on the right.
pub fn header(p: &Platform, bounds: Rect, title: &str, badge_text: Option<(&str, Variant)>) {
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        bounds.h as u32,
        tokens::color::BRAND,
    );
    p.display.draw_text(
        bounds.x + tokens::space::SM,
        bounds.y + 3,
        title,
        Color::BLACK,
    );
    if let Some((b_text, b_variant)) = badge_text {
        // Right-aligned. Pad text by a couple pixels for a "pill" feel.
        let (w, _) = Size::Sm.metrics();
        let pill_w = (b_text.chars().count() as i32) * w + 6;
        let x = bounds.right() - pill_w - tokens::space::SM;
        p.display
            .fill_rect(x, bounds.y + 2, pill_w as u32, 12, tokens::color::BG);
        p.display
            .draw_text(x + 3, bounds.y + 3, b_text, b_variant.fg());
    }
}

/// Y-coordinate of the first content row below the standard 16-px header.
/// Convenience for demos that don't capture `layout`'s return value.
pub const CONTENT_Y: i32 = 20;

/// Update just the status pill on the right of the standard header. Use
/// when the pill's text/variant changes independently of the title.
pub fn header_pill(p: &Platform, text: &str, variant: Variant) {
    let (cw, _) = Size::Sm.metrics();
    let w = (text.chars().count() as i32) * cw + 6;
    let x = 240 - w - tokens::space::SM;
    p.display.fill_rect(x, 2, w as u32, 12, tokens::color::BG);
    p.display.draw_text(x + 3, 3, text, variant.fg());
}

/// Bottom hint line. Muted, full-width clear before draw.
pub fn footer(p: &Platform, bounds: Rect, hint: &str) {
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        bounds.h as u32,
        tokens::color::BG,
    );
    p.display.draw_text(
        bounds.x + tokens::space::SM,
        bounds.y,
        hint,
        tokens::color::MUTED,
    );
}

/// Draw text. If `x < 0`, the text is centered within the screen width.
/// Pass `Size::Lg` for headlines, `Size::Sm` for body / values / labels.
pub fn text(p: &Platform, x: i32, y: i32, text: &str, size: Size, variant: Variant) {
    let (cw, _) = size.metrics();
    let px = if x < 0 {
        // x = -1 → center horizontally on screen.
        let text_w = (text.chars().count() as i32) * cw;
        (Rect::screen().w - text_w) / 2
    } else {
        x
    };
    match size {
        Size::Sm => p.display.draw_text(px, y, text, variant.fg()),
        Size::Lg => p.display.draw_text_big(px, y, text, variant.fg()),
    }
}

/// Centered helper: shorthand for [`text`] with the centering convention.
pub fn text_centered(p: &Platform, y: i32, t: &str, size: Size, variant: Variant) {
    text(p, -1, y, t, size, variant);
}

/// Card / panel with optional title strip. Draws a 1px border + clear
/// interior. Returns the inner content `Rect` (padding stripped).
pub fn card(p: &Platform, bounds: Rect, title: Option<&str>) -> Rect {
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        bounds.h as u32,
        tokens::color::SURFACE,
    );
    // 1px border (4 edges).
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        1,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.x,
        bounds.bottom() - 1,
        bounds.w as u32,
        1,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        1,
        bounds.h as u32,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.right() - 1,
        bounds.y,
        1,
        bounds.h as u32,
        tokens::color::BORDER,
    );

    let mut inner = bounds.shrink(tokens::space::SM);
    if let Some(t) = title {
        p.display.draw_text(
            bounds.x + tokens::space::SM,
            bounds.y + 3,
            t,
            tokens::color::MUTED,
        );
        // Separator under title.
        let sep_y = bounds.y + 14;
        p.display.fill_rect(
            bounds.x + 1,
            sep_y,
            (bounds.w - 2) as u32,
            1,
            tokens::color::BORDER,
        );
        inner.y = sep_y + tokens::space::SM;
        inner.h = bounds.bottom() - inner.y - tokens::space::SM;
    }
    inner
}

/// Inline badge / pill with semantic variant. Renders at `(x, y)`,
/// auto-sized to the text. Use for "CONNECTED" / "OFFLINE" / score chips.
pub fn badge(p: &Platform, x: i32, y: i32, label: &str, variant: Variant) {
    let (cw, _) = Size::Sm.metrics();
    let w = (label.chars().count() as i32) * cw + 6;
    p.display
        .fill_rect(x, y, w as u32, 12, tokens::color::SURFACE);
    p.display.fill_rect(x, y, w as u32, 1, variant.fg());
    p.display.fill_rect(x, y + 11, w as u32, 1, variant.fg());
    p.display.fill_rect(x, y, 1, 12, variant.fg());
    p.display.fill_rect(x + w - 1, y, 1, 12, variant.fg());
    p.display.draw_text(x + 3, y + 1, label, variant.fg());
}

/// A label : value row, full screen-width, left-label / right-value. Clears
/// its own row first so it's safe to call every frame.
pub fn key_value(p: &Platform, y: i32, label: &str, value: &str) {
    p.display.fill_rect(0, y, 240, 11, tokens::color::BG);
    p.display
        .draw_text(tokens::space::SM, y, label, tokens::color::MUTED);
    let (cw, _) = Size::Sm.metrics();
    let vw = (value.chars().count() as i32) * cw;
    let vx = (240 - vw - tokens::space::SM).max(80);
    p.display.draw_text(vx, y, value, tokens::color::FG);
}

/// Horizontal progress bar with semantic fill color. `value` is clamped to
/// `[0.0, 1.0]`.
pub fn progress(p: &Platform, bounds: Rect, value: f32, variant: Variant) {
    let value = value.clamp(0.0, 1.0);
    // Outline.
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        bounds.h as u32,
        tokens::color::BG,
    );
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        bounds.w as u32,
        1,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.x,
        bounds.bottom() - 1,
        bounds.w as u32,
        1,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.x,
        bounds.y,
        1,
        bounds.h as u32,
        tokens::color::BORDER,
    );
    p.display.fill_rect(
        bounds.right() - 1,
        bounds.y,
        1,
        bounds.h as u32,
        tokens::color::BORDER,
    );
    // Fill.
    let inner_w = (bounds.w - 2).max(0);
    let fill_w = ((inner_w as f32) * value) as i32;
    if fill_w > 0 {
        p.display.fill_rect(
            bounds.x + 1,
            bounds.y + 1,
            fill_w as u32,
            (bounds.h - 2) as u32,
            variant.fg(),
        );
    }
}

/// Render the 5 Cardputer modifier states (FN/SHIFT/CTRL/OPT/ALT) as a row.
/// Held modifiers light up in the success variant; idle ones are muted.
pub fn modifiers(p: &Platform, y: i32, ev: &KeyEvents) {
    let row = [
        ("FN", ev.fn_),
        ("SHIFT", ev.shift),
        ("CTRL", ev.ctrl),
        ("OPT", ev.opt),
        ("ALT", ev.alt),
    ];
    p.display.fill_rect(0, y, 240, 11, tokens::color::BG);
    let mut x = tokens::space::SM;
    for (label, on) in row {
        let v = if on { Variant::Success } else { Variant::Muted };
        p.display.draw_text(x, y, label, v.fg());
        x += (label.len() as i32) * tokens::typo::SM.0 + tokens::space::MD;
    }
}

/// Render a "keycap" — small monospace label inside a bordered box. Use for
/// "show what physical key does what" overlays. `pressed=true` swaps fg/bg
/// to make it look depressed.
pub fn key_cap(p: &Platform, x: i32, y: i32, label: &str, pressed: bool) {
    let (cw, _) = Size::Sm.metrics();
    let w = (label.chars().count() as i32) * cw + 6;
    let (fill, fg) = if pressed {
        (tokens::color::PRIMARY, Color::BLACK)
    } else {
        (tokens::color::SURFACE, tokens::color::FG)
    };
    p.display.fill_rect(x, y, w as u32, 14, fill);
    p.display
        .fill_rect(x, y, w as u32, 1, tokens::color::BORDER);
    p.display
        .fill_rect(x, y + 13, w as u32, 1, tokens::color::BORDER);
    p.display.fill_rect(x, y, 1, 14, tokens::color::BORDER);
    p.display
        .fill_rect(x + w - 1, y, 1, 14, tokens::color::BORDER);
    p.display.draw_text(x + 3, y + 2, label, fg);
}

/// A single list-item row inside a scroll list. `selected=true` inverts
/// the background for keyboard-focus highlighting.
pub fn list_item(
    p: &Platform,
    bounds: Rect,
    label: &str,
    badge_text: Option<&str>,
    selected: bool,
) {
    let (bg, fg) = if selected {
        (tokens::color::PRIMARY, Color::BLACK)
    } else {
        (tokens::color::BG, tokens::color::FG)
    };
    p.display
        .fill_rect(bounds.x, bounds.y, bounds.w as u32, bounds.h as u32, bg);
    p.display
        .draw_text(bounds.x + tokens::space::SM, bounds.y + 2, label, fg);
    if let Some(b) = badge_text {
        let (cw, _) = Size::Sm.metrics();
        let bw = (b.chars().count() as i32) * cw;
        p.display
            .draw_text(bounds.right() - bw - tokens::space::SM, bounds.y + 2, b, fg);
    }
}

/// Centered modal overlay with title + body. Draws on top of whatever's
/// already on screen. The caller is responsible for re-drawing the
/// background after dismissal.
pub fn modal(p: &Platform, title: &str, body: &str) {
    let outer = Rect::new(20, 30, 200, 70);
    let inner = card(p, outer, Some(title));
    text_centered(p, inner.y + 6, body, Size::Sm, Variant::Default);
}
