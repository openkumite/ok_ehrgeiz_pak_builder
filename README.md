# Ehrgeiz for OpenKumite (alpha)

A plugin for [OpenKumite](https://github.com/openkumite/openkumite) that makes a playable game pak from your own
**Ehrgeiz: God Bless the Ring disc for PlayStation, USA (SLUS-00809)**. It runs on your device and contains no game data.
Keep the pak it makes for your own use.

The [converter](https://github.com/openkumite/ok_ehrgeiz_converter) supplies the models, motions, arenas, pictures and
sounds. The game is a Rust WebAssembly module with rules of its own. It needs no BIOS and no emulator.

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

The pak is about 175 MB, or 15 MB with `--without ehrgeiz/music`.

## Controls

**1 PLAYER VS CPU** or **2 PLAYERS** on one device. Pick a fighter with Left / Right and a costume with Up / Down.
Against the CPU you then pick its fighter too. Two rounds win a match; a round lasts 60 seconds.

| Action | Pad button | Keyboard, one player | Two players: first | Two players: second |
| --- | --- | --- | --- | --- |
| Move, also into and out of the screen | Directions | Arrows | W A S D | Arrows |
| High attack; with toward the opponent, a kick | 1 | U | F | ; |
| Low attack | 2 | I | G | ' |
| Special | 3 | J | V | . |
| Guard | 4 | K | B | / |
| Jump | L1 / R1 | L | H | Backslash |

A strike that hits can go straight into a stronger one: high, kick, low, special. Guard stops every strike for a little
damage. A jump clears low attacks, and a step into or out of the screen evades. Enter pauses and shows the controls.

## What the alpha covers

All 18 characters in every costume, and nine arenas. The original's move tables, hit volumes and AI are not decoded, so
the damage, timing, CPU and camera are this pak's own. The motions were chosen by measuring the converted clips. The
sounds were chosen by their length and spectrum, and the disc does not tell which track belongs to which arena.

Not here: throws, weapon attacks, the arcade ladder, the Airship arena (its floor has several levels), the quest mode, the
minigames, the movies and online matches.

## Development

- `src/` is the shared `PakBuilder`, the command line and the WASI module.
- `game/src/roster.rs` names the motions and files the game uses; the builder includes it to keep only those.
- `game/src/fight.rs` has the rules and the CPU, `view.rs` and `model.rs` the picture, `lib.rs` the pages.
- `sh check.sh` runs everything. These variables add a conversion of the disc and pictures from the engine:

```sh
EHRGEIZ_DISC="/path/to/Ehrgeiz (USA).zip" OK_EHRGEIZ_PAK="$PWD/out/ehrgeiz.pak" OPENKUMITE="/path/to/openkumite" sh check.sh
```

- `CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out` makes `out/ehrgeiz.builder`. A tag `vX.Y.Z` releases it.

[MIT](LICENSE). Unofficial, unaffiliated with Square, DreamFactory or Namco. Ehrgeiz belongs to its respective owners.
