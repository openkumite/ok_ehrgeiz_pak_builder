# Ehrgeiz for OpenKumite (alpha)

A plugin for [OpenKumite](https://github.com/openkumite/openkumite) that makes a playable game pak from your own
**Ehrgeiz: God Bless the Ring disc for PlayStation, USA (SLUS-00809)**. It runs on your device and contains no game data.
Keep the pak it makes for your own use.

The [converter](https://github.com/openkumite/ok_ehrgeiz_converter) supplies the models, motions, arenas, pictures and
sounds, and this builder reads the fighters' moves. The game is a native reimplementation in Rust, built as a
WebAssembly module. It needs no BIOS and no emulator.

## Install and play

[Download `ehrgeiz.builder`](https://github.com/openkumite/ok_ehrgeiz_pak_builder/releases/latest) and add it in
OpenKumite (GAME DATA, PAK BUILDERS, ADD ONE FROM A FILE). Then choose your disc: a CUE with its BIN beside it, a CHD, or
a ZIP or 7z of them. An ISO works too, without music.

Or make the pak from source, with stable Rust and `sh`:

```sh
rustup target add wasm32-wasip1
mkdir -p out
cargo run --locked --release -- ehrgeiz out/ehrgeiz.pak --ehrgeiz "/path/to/Ehrgeiz (USA).zip"
openkumite out/ehrgeiz.pak
```

The pak is about 270 MB, or 86 MB with `--without ehrgeiz/music`. Making it takes about 650 MB of free space.

## Modes

The first page has the four panels of the original. **Ehrgeiz** leads to its title, where Left / Right choose:

- **Arcade Mode**: eleven opponents, one in every arena, Django last. The winner poses and leaves the arena for the next.
- **VS Mode** and **VS Computer**: one match on a stage of your choice, each fighter with their own hit points.
- **2 vs 2** and **Free for All** (three or four fighters): Up / Down sets how many people play, the CPU plays the others.
- **Online**: the same matches for two to four computers.
- **Practice**: an opponent who does nothing, and no clock.
- **Options**: CPU level, rounds to win, time, hit points and music. They are kept.
- **Exit Game** closes the game; the pause menu has it too.

**Mini Games** has the Infinity Battle: one opponent after another with the same stamina. The seconds left come back as
stamina, and the heart vessels store what is too much. A win without a scratch brings another vessel.

## Controls

Pick a fighter with Left / Right. High chooses the first costume, the other attack buttons the second. Enter pauses and
shows the controls.

| Action | Pad button | Keyboard, one player | Two players: first | Two players: second |
| --- | --- | --- | --- | --- |
| Move, also into and out of the screen | Directions | Arrows | W A S D | Arrows |
| High attack | 1 | U | F | ; |
| Low attack | 2 | I | G | ' |
| Special; hold to charge | 3 | J | V | . |
| Guard | 4 | K | B | / |
| Jump | L1 / R1, or Guard + Special | L | H | Backslash |

- Guard + High + Low up close throws. The victim can press High or Low in time to break free.
- Special + High or Low is a stronger strike. Pressing on during a strike goes through its combination.
- Running, or sweeping the stick around, gives other strikes.
- Whoever stands still stops high and middle strikes. Guard ducks and stops the low ones; nothing stops a strike from
  behind, or a special's shot.
- A special takes from the pink gauge, which only a new round fills.
- Cloud and Sephiroth draw their swords with Special; what follows are sword strikes.

## Online

The players meet through a [matchbox](https://github.com/johanhelsing/matchbox) server, which one of you runs:

```sh
cargo install matchbox_server
matchbox_server 0.0.0.0:3536
```

Everyone enters the same server address (`ws://HOST:3536`), room code and number of players. One creates the room and the
others join. Player 1 chooses the arena. All need the same pak and OpenKumite version. There is no STUN or TURN server, so
the players must reach each other directly, as on one local network or a VPN.

## What the alpha covers

All 18 characters in every costume (16 can be chosen, as Rio and the nameless beast belong to the quest), and the eleven
stages in both versions: the arcade has its own. Read from the disc: each fighter's moves and the commands that lead from
one to the next, their frames, damage, sounds and dust, the throws, the weapon strikes, which reaction follows which blow,
and all the pictures and letters of the menus.

Measured on the original: walking, running and jumping, the round's course, the display, the camera's distance and the
music of each stage.

This pak's own: the CPU, the order of the arcade after the first opponent, how strong the infinity battle's vessels are,
the body sizes, the looks of most specials, and the voices of the hidden fighters. Each stage has one level: there is no
climbing onto ledges, and no ring out.

Not here yet: the quest, the Battle Runner, the Battle Beach, the Battle Panel, the tutorial and the movies. Matches of
four and online play are additions.

## Development

- `src/` is the shared `PakBuilder`, the command line and the WASI module.
- `src/moves.rs` reads the fighters' move scripts, and `src/motions.rs` packs their motions.
- `game/src/roster.rs` names the files and action numbers the game uses; the builder includes it to keep only those.
- `game/src/kit.rs` parses the moves in the pak.
- `game/src/fight.rs` has the rules and the CPU, `view.rs` and `model.rs` the picture, `ui.rs` the pictures and letters, `lib.rs` the pages.
- `sh check.sh` runs everything, fuzz tests included. These variables add a conversion of the disc, pictures from the
  engine, and fights with every fighter's own moves (a folder with the pak's `assets/moves/*.txt`):

```sh
EHRGEIZ_DISC="/path/to/Ehrgeiz (USA).zip" OK_EHRGEIZ_PAK="$PWD/out/ehrgeiz.pak" OPENKUMITE="/path/to/openkumite" \
  EHRGEIZ_MOVES="/path/to/moves" sh check.sh
```

- `CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out` makes `out/ehrgeiz.builder`. A tag `vX.Y.Z` releases it.

[MIT](LICENSE). Unofficial, unaffiliated with Square, DreamFactory or Namco. Ehrgeiz belongs to its respective owners.
