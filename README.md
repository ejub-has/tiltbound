# Tiltbound

An action-adventure pinball game: climb 34 single-screen rooms by shooting the ball through doorways. Written in Rust, compiled to WebAssembly, playable in a browser.

```mermaid
flowchart LR
    Plaza["Plunger Plaza"] --> W1["1 Mossy Meadow"]
    Plaza -->|"4 stars"| W2["2 Sunscorch Dunes"]
    Plaza -->|"6 stars"| Court["Upper Court"]
    Plaza -->|"blue coins"| Arcade["Arcade: 5 minigames"]
    Court -->|"9 stars"| W3["3 Icicle Hollow"]
    Court -->|"14 stars"| W4["4 Sunken Reef"]
    Court -->|"19 stars"| W5["5 Clockwork Works"]
    Court -->|"5 boss keys"| Gate["Citadel Gate"]
    Gate -->|"25 stars"| King["The Tilt King"]
```

Each world has five rooms and a boss. A drained ball drops to the room below, where switches, crates and foes have reset.

A ball entering a room falls gently, and doors ignore it, until a flipper touches it. If it drains untouched you get one free serve per visit.

## Controls

| Action | Keyboard | Touch |
|---|---|---|
| Left / right flipper | <kbd>←</kbd> <kbd>→</kbd>, <kbd>Z</kbd> <kbd>M</kbd>, or <kbd>A</kbd> <kbd>D</kbd> | L / R |
| Nudge (too many = tilt) | <kbd>↑</kbd> or <kbd>W</kbd> | Nudge |
| Use item, confirm | <kbd>Space</kbd> or <kbd>Enter</kbd> | Item / OK |
| Map and pause | <kbd>Esc</kbd> or <kbd>P</kbd> | Map |

## Worlds

| World | What it does to the ball | Boss |
|---|---|---|
| Mossy Meadow | Baseline | Bramblehog paces the lawn |
| Sunscorch Dunes | Sand patches kill speed | Kheprum burrows and resurfaces |
| Icicle Hollow | No rolling drag, almost no grip, lively bounces | Frostmaw hides behind ice shards |
| Sunken Reef | Low gravity, thick water, currents | Inkerton pulls and pushes the ball |
| Clockwork Works | Heavier gravity, rotors, conveyors | Ticktock swings two arms |

## Build and run

Needs [Rust](https://rustup.rs) with the `wasm32-unknown-unknown` target, and Bash (Git Bash on Windows).

```sh
rustup target add wasm32-unknown-unknown
bash build.sh
python -m http.server -d dist 8000
```

Then open <http://localhost:8000>. Opening `index.html` straight from disk does not work, because browsers block module scripts on `file://`.

## Deploy to GitHub Pages

> [!IMPORTANT]
> In the repository, set **Settings → Pages → Source** to **GitHub Actions** once. Without it the deploy job fails.

After that, every push to `main` runs [`pages.yml`](.github/workflows/pages.yml): lint, test, build, publish. All URLs are relative, so the site works under `/<repo-name>/`. It is single-threaded and needs no special response headers.

## How it fits together

```mermaid
flowchart TB
    subgraph wasm["Rust to WebAssembly, no dependencies"]
        rooms["rooms.rs: every room as data"] --> sim["sim.rs: 480 Hz physics, foes, bosses"]
        sim --> game["game.rs: progress, menus, saves"]
        game --> render["render.rs: software renderer"]
    end
    main["web/main.js: clock, input, canvas, sound, storage"] -->|"tick(buttons)"| game
    render -->|"240x160 pixels"| main
```

- **Graphics.** The picture is 240×160 in 15-bit colour, like a GBA. Each room is ray-marched once into a still with baked shadows; moving objects are small 3D models tested against its depth.
- **Tests.** `cargo test` has a clumsy bot play every room to prove each door, star, boss and minigame is reachable, then a bot with rough aim play the whole campaign, world by world, using only button presses. `tests/entry.rs` checks that every way into a room leaves time to react.
- **Room pictures.** `cargo run --release --example shots -- OUT_DIR 2 7 13` writes PPM images, handy when editing rooms.

> [!NOTE]
> If you add a room or move a star, run `cargo test`: it reports doors and stars that became unreachable and star gates that lock the player out.
