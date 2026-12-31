//! Tiltbound: an action-adventure pinball game that runs in a browser.
//!
//! The functions below are the whole WebAssembly interface; `web/main.js` is
//! the only caller. Pixels and saves are shared through linear memory.
pub mod game;
pub mod math;
pub mod render;
pub mod rooms;
pub mod sim;

use game::{Game, Save, SAVE_LEN};
use std::cell::RefCell;

struct Host {
    game: Option<Game>,
    save: [u8; SAVE_LEN],
}
thread_local! {
    static HOST: RefCell<Host> = const { RefCell::new(Host { game: None, save: [0; SAVE_LEN] }) };
}
fn with<T>(f: impl FnOnce(&mut Game) -> T) -> T {
    HOST.with(|h| f(h.borrow_mut().game.as_mut().expect("boot() must run first")))
}

/// Address of the save buffer; write a stored save here before `boot`.
#[no_mangle]
pub extern "C" fn save_ptr() -> *mut u8 {
    HOST.with(|h| h.borrow_mut().save.as_mut_ptr())
}
#[no_mangle]
pub extern "C" fn save_len() -> usize {
    SAVE_LEN
}
/// Starts the game. An empty or unreadable save buffer means a new game.
#[no_mangle]
pub extern "C" fn boot(seed: u32) {
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        let save = Save::from_bytes(&h.save).unwrap_or_default();
        h.game = Some(Game::new(save, seed));
    });
}
/// Advances 1/60 s with a bitmask of held buttons (see `game::LEFT` onwards).
#[no_mangle]
pub extern "C" fn tick(keys: u32) {
    with(|g| g.tick(keys));
}
/// Draws the current frame and returns the address of its RGBA pixels.
#[no_mangle]
pub extern "C" fn render() -> *const u32 {
    with(|g| {
        g.render();
        g.ren.fb.as_ptr()
    })
}
/// Next queued sound effect, or -1.
#[no_mangle]
pub extern "C" fn next_sfx() -> i32 {
    with(|g| if g.sfx.is_empty() { -1 } else { g.sfx.remove(0) as i32 })
}
#[no_mangle]
pub extern "C" fn tune() -> usize {
    with(|g| g.tune())
}
/// Refreshes the save buffer; returns 1 if there is something new to store.
#[no_mangle]
pub extern "C" fn take_save() -> i32 {
    HOST.with(|h| {
        let h = &mut *h.borrow_mut();
        let Some(g) = &mut h.game else { return 0 };
        if !std::mem::take(&mut g.dirty) {
            return 0;
        }
        h.save = g.save.to_bytes();
        1
    })
}
