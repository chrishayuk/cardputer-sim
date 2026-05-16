//! Cardputer demo: classic snake using the cardputer-ui design system.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::format;

use cardputer::prelude::*;
use cardputer::ui::{self, tokens, Size, Variant};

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

const CELL: i32 = 8;
const GRID_W: i32 = 30;
const GRID_H: i32 = 13;
const PLAY_Y: i32 = ui::CONTENT_Y;
const TICK_MS: u64 = 120;

const SNAKE_BODY: Color = Color::rgb(0x40, 0xC0, 0x80);
const HEAD: Color = Color::rgb(0xA0, 0xFF, 0xC0);
const FOOD: Color = Color::rgb(0xFF, 0x40, 0x40);

#[derive(Copy, Clone, PartialEq, Eq)]
struct P {
    x: i32,
    y: i32,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Dir {
    N,
    S,
    E,
    W,
}

impl Dir {
    fn delta(self) -> P {
        match self {
            Dir::N => P { x: 0, y: -1 },
            Dir::S => P { x: 0, y: 1 },
            Dir::E => P { x: 1, y: 0 },
            Dir::W => P { x: -1, y: 0 },
        }
    }
    fn opposite(self, other: Dir) -> bool {
        matches!(
            (self, other),
            (Dir::N, Dir::S) | (Dir::S, Dir::N) | (Dir::E, Dir::W) | (Dir::W, Dir::E),
        )
    }
}

struct Game {
    snake: VecDeque<P>,
    dir: Dir,
    food: P,
    rng: u32,
    score: u32,
    dead: bool,
}

impl Game {
    fn new(seed: u32) -> Self {
        let mut snake = VecDeque::new();
        snake.push_back(P { x: 5, y: 5 });
        snake.push_back(P { x: 4, y: 5 });
        snake.push_back(P { x: 3, y: 5 });
        let mut g = Self {
            snake,
            dir: Dir::E,
            food: P { x: 0, y: 0 },
            rng: seed | 1,
            score: 0,
            dead: false,
        };
        g.place_food();
        g
    }

    fn rand(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn place_food(&mut self) {
        loop {
            let p = P {
                x: (self.rand() % GRID_W as u32) as i32,
                y: (self.rand() % GRID_H as u32) as i32,
            };
            if !self.snake.iter().any(|s| *s == p) {
                self.food = p;
                return;
            }
        }
    }

    fn step(&mut self) {
        if self.dead {
            return;
        }
        let head = *self.snake.front().unwrap();
        let d = self.dir.delta();
        let next = P {
            x: head.x + d.x,
            y: head.y + d.y,
        };
        if next.x < 0 || next.x >= GRID_W || next.y < 0 || next.y >= GRID_H {
            self.dead = true;
            return;
        }
        let about_to_grow = next == self.food;
        let body_len = if about_to_grow {
            self.snake.len()
        } else {
            self.snake.len() - 1
        };
        if self.snake.iter().take(body_len).any(|s| *s == next) {
            self.dead = true;
            return;
        }
        self.snake.push_front(next);
        if about_to_grow {
            self.score += 1;
            self.place_food();
        } else {
            self.snake.pop_back();
        }
    }

    fn turn(&mut self, d: Dir) {
        if !self.dir.opposite(d) {
            self.dir = d;
        }
    }
}

fn draw_cell(p: &Platform, pt: P, c: Color) {
    p.display.fill_rect(
        pt.x * CELL,
        PLAY_Y + pt.y * CELL,
        CELL as u32,
        CELL as u32,
        c,
    );
}

fn draw(p: &Platform, g: &Game) {
    p.display
        .fill_rect(0, PLAY_Y, 240, (GRID_H * CELL) as u32, tokens::color::BG);

    for (i, &cell) in g.snake.iter().enumerate() {
        draw_cell(p, cell, if i == 0 { HEAD } else { SNAKE_BODY });
    }
    draw_cell(p, g.food, FOOD);

    let score_text = format!("{:03}", g.score);
    ui::header_pill(p, &score_text, Variant::Success);

    if g.dead {
        p.display.fill_rect(40, 50, 160, 36, tokens::color::BG);
        ui::text_centered(p, 52, "GAME OVER", Size::Lg, Variant::Destructive);
        ui::text_centered(p, 76, "enter to restart", Size::Sm, Variant::Muted);
    }
}

fn firmware(p: Platform) {
    ui::layout(&p, "snake", Some("wasd=steer  enter=restart  esc=quit"));

    let mut g = Game::new(p.time.millis() as u32);
    draw(&p, &g);
    let mut last_tick = p.time.millis();

    loop {
        let ev = p.keyboard.poll();
        if ev.escape {
            return;
        }
        for &c in &ev.chars {
            match c {
                'w' | 'W' => g.turn(Dir::N),
                's' | 'S' => g.turn(Dir::S),
                'a' | 'A' => g.turn(Dir::W),
                'd' | 'D' => g.turn(Dir::E),
                _ => {}
            }
        }
        if ev.enter && g.dead {
            g = Game::new(p.time.millis() as u32);
            draw(&p, &g);
            last_tick = p.time.millis();
            continue;
        }

        let now = p.time.millis();
        if now.saturating_sub(last_tick) >= TICK_MS && !g.dead {
            g.step();
            draw(&p, &g);
            last_tick = now;
        }

        p.time.delay_ms(16);
    }
}
