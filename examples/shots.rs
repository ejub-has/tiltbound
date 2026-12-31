//! Writes PPM pictures of rooms: `cargo run --release --example shots -- OUT_DIR ID...`
use std::io::Write;
use tiltbound::{game::*, render::*, rooms::*, sim::*};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, ids) = args.split_first().expect("usage: shots OUT_DIR ID...");
    for id in ids.iter().map(|a| a.parse::<usize>().expect("room ids are numbers")) {
        let ctx = Ctx { stars: 10, blue_ready: true, tent_here: true, ..Default::default() };
        let mut g = Game::new(Save::default(), 1);
        g.sim = Sim::new(room(id), ctx, Entry::Below, 3);
        g.room = id;
        for _ in 0..55 {
            g.tick(0); // finish the opening wipe
            g.sim.tick(false, true, false);
        }
        g.mode = Mode::Play;
        g.render();
        let mut f = std::fs::File::create(format!("{dir}/{id:02}.ppm")).expect("OUT_DIR must exist");
        write!(f, "P6\n{W} {H}\n255\n").unwrap();
        let px: Vec<u8> = g.ren.fb.iter().flat_map(|c| c.to_le_bytes()[..3].to_vec()).collect();
        f.write_all(&px).unwrap();
        println!("{id:2} {}", g.sim.room.name);
    }
}
