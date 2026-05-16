//! Cardputer demo: classic snake on a 30×15 grid (8 px cells).
//!
//! Controls: `w/a/s/d` to steer, Enter to (re)start, Esc to quit.
//! Demonstrates: game loop, multi-cell display drawing, keyboard event
//! dispatch, deterministic-ish food placement, and self-collision logic.

#![cfg_attr(feature = "device", no_std)]
#![cfg_attr(feature = "device", no_main)]

extern crate alloc;

use alloc::collections::VecDeque;
use alloc::format;

use cardputer::prelude::*;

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
const GRID_H: i32 = 15;
const PLAY_Y: i32 = 15; // top bar = 14 px, leave a 1 px gap
const TICK_MS: u64 = 120;

const BG: Color = Color::BLACK;
const SNAKE: Color = Color::rgb(0x40, 0xC0, 0x80);
const HEAD: Color = Color::rgb(0xA0, 0xFF, 0xC0);
const FOOD: Color = Color::rgb(0xFF, 0x40, 0x40);
const HEADER: Color = Color::rgb(0xFF, 0x80, 0x10);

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
    /// Simple LCG seeded from millis — deterministic enough for tests,
    /// random enough that it feels live.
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
        // xorshift32
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn place_food(&mut self) {
        loop {
            let x = (self.rand() % GRID_W as u32) as i32;
            let y = (self.rand() % GRID_H as u32) as i32;
            let p = P { x, y };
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
        // Wall collision.
        if next.x < 0 || next.x >= GRID_W || next.y < 0 || next.y >= GRID_H {
            self.dead = true;
            return;
        }
        // Self collision (skip the tail since it'll move out of the way
        // this tick, unless we're growing).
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
    p.display.fill(BG);
    p.display.fill_rect(0, 0, 240, 14, HEADER);
    p.display.draw_text(4, 3, "snake", Color::BLACK);
    let scoreline = format!("score {}", g.score);
    p.display.draw_text(180, 3, &scoreline, Color::BLACK);

    // Snake body, head highlighted.
    for (i, &cell) in g.snake.iter().enumerate() {
        draw_cell(p, cell, if i == 0 { HEAD } else { SNAKE });
    }
    draw_cell(p, g.food, FOOD);

    if g.dead {
        p.display.fill_rect(50, 50, 140, 32, Color::BLACK);
        p.display.draw_text(70, 56, "GAME OVER", Color::WHITE);
        p.display
            .draw_text(64, 68, "enter to restart", Color::rgb(0xC0, 0xC0, 0xC0));
    }
}

fn firmware(p: Platform) {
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
