//! Exercise production modules that need only the standard library.
//! The native jobs also test them inside the full application with Zig.

#[path = "../src/client/direct_graphics.rs"]
mod direct_graphics;
#[path = "../src/client/endpoint/health.rs"]
mod health;
#[path = "../src/pane/kitty_keyboard.rs"]
mod kitty_keyboard;
#[path = "../src/metadata_tokens.rs"]
mod metadata_tokens;
#[path = "../src/terminal_effects.rs"]
mod terminal_effects;
#[path = "../src/terminal_theme.rs"]
mod terminal_theme;
#[path = "../src/thread_spawn.rs"]
mod thread_spawn;
#[path = "../src/client/timer.rs"]
mod timer;
